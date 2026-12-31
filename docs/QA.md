# QA pass 1 — December 2026

## Bugs found and fixed

| Area | Bug | Fix |
|---|---|---|
| Engine | Banishing a token *copy* (e.g. from a copy effect) put a real card into the banish pile, so the card count went up | Copies are treated as tokens when banished (`effects.rs`), also in Star Spring and Temporal Breach |
| Engine | Shady Spectacles copies turned back into the wrong card when they left play | Units that leave play return as `orig_id` everywhere |
| Engine | Orianna's animated unit landed at a battlefield without contesting it | Contest after `put_unit` (`meta4.rs`) |
| Engine | Facebreaker / Riposte looked playable when their second required target didn't exist | `play_info` checks every later required target slot |
| Engine | Banishing a unit left its gear attached to nothing | Banish detaches gear |
| App | Game-over title overlapped the battlefield names behind it | Solid band behind VICTORY / DEFEAT |
| App | "1 turns" on the game-over line | Plural fixed |
| App | A `decks.json` that failed to parse would lose those decks on the next save | The file is copied to `decks.json.bak` first and the warning says so |

## New QA tooling

- `cargo run --release --example qa -- <games> <seed> random|meta`: plays AI-vs-AI games and checks invariants every step: unique uids, card conservation, rune pools, gear attachment, lethal damage cleared, showdowns, and points vs winner.
- `cargo run --release --example cardcheck`: plays every card (including abilities, legends and battlefields) in a test setup.
- `crates/engine/tests/qa.rs`: meta decks round-trip through text, code and TTS formats; there are invariant games and regression tests for the copy-banish and Facebreaker bugs.
- App tests: a full app loop finishes games at every AI level, the damage-assignment modal logs combat exactly once, and builder edge cases are covered (legend swap, 12-rune cap, sideboard limits).
- Debug scenes for screenshots: `RB_SCENE=assign|baron|pick|neeko|builder|decks|log|rules|over`.

## Final numbers

- 72 tests pass and the build has no warnings.
- Invariant sweeps: 2,300 random-card games and 900 meta-deck games, with 0 panics, 0 stalls and 0 invariant breaks.
- Card smoke test: 1,062 of 1,085 cards ran cleanly. The other 23 can't be played in the generic test setup (Reaction-only timing, conditional targets, Time Warp / Elder Dragon costs, Perched Grimwyrm's location, Ol' Poro's turn limit). They aren't known to be broken.

## Known and accepted

- A showdown can be open at the start of a turn when Orianna animates something in the Beginning Phase. This is a correct ruling.
- Long unit names get clipped on small card tiles (e.g. "Jeweled Colossus" in the assign modal).

## Not tested here

- The Windows build. This sandbox can't cross-compile, so build it with `cargo build --release` on Windows.
- Live riftdecks.com and TCGCSV fetches. The network is blocked here. The parsers are tested against saved pages.
- Real mouse play. Nobody has played a full game by hand yet.


# QA pass 2 — rules conformance (Dec 1, 2026)

The second pass checked the engine against the Core Rules (Oct 9, 2026; still current on the Rules Hub), the Tournament Rules and the printed card text.

## Rules bugs found and fixed

There are 12 rules fixes in all; `docs/RULES_AUDIT.md` (rows 16–27) has one row per fix, with the rule numbers. The ones you'd notice in play:

- **Combat results.** When both sides still had units after damage, the defender counted as winning. By the rules (468.3.d) nobody wins, so Draven's "first time I win a combat, score 1" and similar effects no longer fire on a hold.
- **Burn out.** A player with an empty deck and an empty trash now keeps burning out until the opponent wins (432.3). Burning past the end of the deck (Kennen, Death Mark, Minefield, Shadow Temple) now burns out (432.1).
- **Final Point.** The rule now also applies when you're already at 8 or more in a tie (473.1.b).
- **Deflect.** Deflect is now paid when a triggered ability picks its target (e.g. Riptide Rex) and when a card is played from face down (e.g. Hidden Blade). Both used to skip it.
- **Costs.** The [C] in Repeat and Flow costs must be Power of the card's domain, not any domain. A Seal's Power is its own domain. The rune pool empties at the start of the Main Phase.
- **Trigger order in combat.** The attacker's triggers now go on the chain first (466.2.d.1), even when the attacker isn't the turn player.
- **Tank and Backline.** A unit with both keywords could make every damage assignment illegal. Now the assigning player picks which keyword it follows (467.2.c.8).
- **Deck building.** Unique cards are limited to one copy. The sideboard holds up to 10 cards, and copy limits count the deck and sideboard together (Tournament Rules 601.1.c, 403.3). Runes, battlefields and legends can't go in the sideboard.

## Card bugs found and fixed

- **Hunters' Circle and Ornn's Forge** used to refund 1 Energy after the play, so a card that cost exactly 1 more than your runes couldn't be played. They now lower the cost before you pay.
- **Astral Heron's** discount now includes the [A][A] Power, not just the 2 Energy.
- **Raging Firebrand's** discount now goes only to the next spell, as printed. It used to apply to the next card of any kind.
- **Crumbling Sands** now counts spells, not cards.
- **Undertitan** now adds its [2] Energy whenever any effect reveals it. Before, only Rek'Sai, Void Burrower's reveal did.
- **Pyke, Dockside Butcher** can now pay his [C] additional cost when played from face down.
- **Riven, Deserter** can now exhaust any ready friendly unit to pay for her ability. Before, it was shown as usable but then refused.
- **Switcheroo** only offers first targets that have a second unit at the same battlefield.
- **Dragon Roost's** extra [A][A] is now part of the playability check. Before, the play could be offered and then refused for lack of runes.

## New QA tools

- `tests/rules2.rs`: 47 tests, one per rule or ruling probed (combat results, scoring, burn out, keywords, timing, costs, deck rules).
- `python3 tools/text_spec.py > /tmp/text_spec.json && cargo run --release --example textcheck -- /tmp/text_spec.json`: reads simple card text ("Draw 2.", "Deal 3 to a unit.", "When you play me, give a unit +2 [S] this turn."), plays each such card on a quiet board and measures the result. All 46 such cards match.
- `cargo run --release --example offerfuzz -- [games] [seed]`: during AI games, tries every card, ability, move and hide the engine says is available, and reports any it then refuses. Across about 13,000 decision points, nothing is offered and then refused after the fixes.
- `cargo run --release --example metacards`: every card in the meta decks, most-played first. All 244 were read against their scripts.

## Final numbers (pass 2)

- 119 tests pass (72 → 119), and the build has no warnings.
- QA sweeps: 1,500 random-card games and 950 meta games, with 0 panics, 0 stalls and 0 invariant breaks.
- Card smoke test: unchanged at 1,062 of 1,085 cards clean.

## Simplifications still in place (by design)

- Triggered abilities choose their targets as they resolve, not when they're put on the chain.
- Kai'Sa, Daughter of the Void's spells-only Power counts as any domain.
- First Mate and Kha'Zix's buff ability only offer friendly units, though the text allows any unit.


# QA pass 3 — Theorycraft (Dec 2, 2026)

## What was checked

- **Deck generator:** for all 58 legends, it built decks with no core, 40 random cores each, every champion unit locked at 3, all Signature cards, and a full 40-card core. That's 3,726 decks in all. Each was checked for:
  - CR 103 legality, exactly 40 / 12 / 3, and playability;
  - no Standard-banned cards;
  - the core at exactly the copies asked for;
  - copy limits, and a champion that matches the legend.
  
  Requests that must fail (an off-domain card, a legend, a rune, a battlefield, a core over 40) were all refused. Tool: `cargo run --release --example theoryqa -- --cores 40`.
- **Full runs:** a short tune and test for every legend (`theoryqa -- --runs`) gave 0 crashes and 0 stalled games across 2,320 final games, and every report covered all 20 matchups.
- **Screen:** checked at 1280×720 and 1480×920 in every state: legend grid, card pool, a run in progress, results, results for an older setup, a cancelled run, and errors.

## Bugs found and fixed

| Bug | Fix |
|---|---|
| A 40-card core without a champion failed with a confusing "couldn't reach 40 cards (41 found)" | The error now says there's no room for a Chosen Champion and how to fix it. |
| Ranges at 0% or 100% claimed false precision (4 wins in 4 games showed as "100% ±14") | Wilson score ranges. 4 of 4 now shows 51–100. Each matchup shows its range as numbers and as a bar. |
| Cancelling a run showed a red "Couldn't finish" and threw away the last results | Cancelling keeps the previous results and shows a neutral "run cancelled". |
| A cancelled run still popped up a "Theorycraft done" message | The finish message now comes from how the run actually ended. |
| After changing the legend or core, the old results looked current | A red notice says the results are for an earlier setup. It goes away if you return to that setup. |
| Every run used the same seed, so "Build & Test again" replayed identical games when tuning was off | Each run gets a fresh seed, so a second run is a second opinion. The command line keeps `--seed` for repeatable runs. |
| Tuner arithmetic could underflow for "any number of cards named" cards (Spiderling) when a list ran more than 3 | Saturating arithmetic. New copies of such cards stop at 3 unless the list already runs more. |
| With every swap already tried, the tuner spun until its time ran out | It stops when there's nothing left to try. |
| The final-test progress bar stopped at halfway when tuning was off | Progress counts only the lists actually being tested. |
| No battlefield fallback when the starting list's battlefields were all illegal | Falls back to any legal battlefield. |
| The same card listed twice in a core (command line) used only the last count | The counts add up. |
| At 1280×720, the card-pool hint ran past the panel and the results header was cut off | Clipped and shortened. The deck list and matchup rows now shrink to fit instead of hiding cards. |
| While running, the disabled settings hid which tuning time and test size were picked | The chosen ones stay lit. |
| The legend grid decoded all 20 meta deck codes every frame | Ranks and the legend list are worked out once. |

## Known limits

- **Results are AI-vs-AI:** the Normal AI plays both sides, so they show how a deck does in its hands.
- **Small upward bias:** the report keeps whichever of the starting and tuned lists did better on the final games, then shows that list's numbers from those same games. Both lists play identical seeds, so their results move together and the bias is small (well under the ± shown). It isn't zero.
- **Weak start for some legends:** a legend with no meta list and no cached riftdecks.com list starts from a list that only shares its domains. The report says so.

## Final numbers (pass 3)

- 128 tests pass, including new ones for:
  - Wilson ranges;
  - the Spiderling cap;
  - stop and cancel;
  - the full-core error;
  - a full app test: build, test, save, play, results going stale, cancel, and changing legend.
- No warnings. The rules and meta sweeps are still clean.

# Pass 4: replays and cards in the battle UI

## What was checked

- **Replays rebuild exactly.** `examples/replaycheck` records AI-vs-AI games on all three levels across the meta decks, saves each to JSON, loads it and rebuilds every position. 105 games: every rebuilt end matched the live game (same log, points, winner and hand sizes). About 150 inputs and 8 KB per game, rebuilt in about 3 ms.
- **The real app path is recorded.** A UI test plays a full Hard game through the app loop (your moves, the AI's worker-thread moves, its prompt answers). The saved replay rebuilds to the same log. A game you leave mid-way is saved as unfinished and rebuilds too.
- **Navigation:** stepping stays in bounds. Turn-back goes to the start of the current turn first, then the one before. Every move in a test game reads as a sentence.
- **List actions:** star, watch, back, and delete with a confirming second click. The rotation keeps the newest 50 plus starred, and unstarring an old game lets the next save drop it.
- **Screenshots** at 1480×920 and 1120×740 (the minimum window): the replay list, the viewer at the start, mid-game and at the end, with the AI's hand shown, the trash browser, and the log with thumbnails and a hovered preview. A run with stand-in art confirmed landscape battlefield scans draw the right way up in landscape slots.

## Bugs found and fixed

- **The AI's smart choices replaced the game with a copy.** That would have dropped the recording. It now works out the answer on a copy and answers the real game, so it plays identically.
- **Landscape scans in landscape slots were turned sideways and squashed.** This showed with art on, on the battlefield pick screen. A scan is now turned only when its shape differs from its slot.
- **"You wins!"** in the log is now "You win!".

## Final numbers (pass 4)

- 141 tests pass (118 engine + 23 UI), no warnings. The meta QA sweep (120 games) shows only the known legitimate turn-start showdown.

# Pass 5: playing a friend

## What was checked
- Two apps in one process (`two_friends_play_a_best_of_three`, run 40+ times with random seeds): lobby, format, both decks arriving intact, battlefield picks, the loser choosing who goes first, sideboarding (the host gets the guest's swapped deck), three games ending move-for-move identical with the same `state_hash`, both replays rebuilding to the same end, back to the lobby, a single game and a concession.
- A forced desync (the guest's RNG corrupted mid-game): caught on the next move, the guest rebuilt from the host's resync.
- A dropped connection: no moves while it's down, then both back in sync after it returns.
- The real network link on one machine (`a_real_connection_on_this_machine`): a wrong code refused, messages both ways, a dropped line redialling by itself, the host leaving ending the guest's link.
- Two release builds in separate processes on separate X displays over a real iroh connection: lobby, setup, a game from both seats, chat, game over. Screenshots in the delivery.

## Bugs found and fixed
- A concession could be undone: the host's moves still in flight made the guest's copy look out of sync, and the resync rebuilt the game without the concession. The host now orders concessions too, a conceded game ignores late moves, and resyncs carry the concession.
- An AI game left on the menu kept its match, so the lobby never started a match. Opening Play a friend now ends it (its replay is saved).
- Both seats' replays of a game had the same file name. Seat 1's now ends in `-s1`.
- The guest leaving looked like a drop to the host, and the host leaving made the guest redial for 2 minutes. A deliberate close is now told apart from a drop.

## Known limits
- Trust-based: both apps hold the whole game, so a modified app could see the other hand.
- Only the guest reconnects on its own. If the host's app closes, the match is gone (both replays are kept up to the last move).
- Untested here: two different home networks. Locally the relay path isn't exercised (no internet in the build sandbox); `Reach::Internet` uses iroh's standard n0 relays and address lookup.

# Pass 6: everything, until it stopped finding bugs

## What was run
- **Multiplayer over a simulated bad network** (`friend_matches_survive_a_bad_network`): about 2,600 seeds of two full matches each. Random decks, formats, picks, sideboarding and concessions; messages delayed (some by 40 ticks); the connection cut at random, from rarely to every ~30 moves; and the joiner's app replaced by a fresh one mid-match. Checked: both copies agree whenever they're caught up, scores agree once the network is quiet, nothing stalls, and at most one replay per seat, each rebuilding cleanly.
- **Multiplayer over the real connection**: two release builds as separate processes, a full Best of 3 each time. In one, the joiner was killed with `kill -9` mid-game and restarted; it caught up and finished the match. Every game's two replays (one per seat) end in the identical position (`replayverify`). The link test also covers a frozen app replaced by a fresh one.
- **Random input through the real UI** (`random_input_*`): about 100,000 random clicks, drags, right clicks, keys, typing, pastes and scrolls at three window sizes, against the AI and between two apps over the simulated network, with jumps into scenes random clicking rarely reaches (live games, damage assignment, Best of 3 game 2, sideboarding, theorycraft results, replays).
- **Rules engine**: 10,900 invariant-checked AI games (random and meta decks), 4,000 random-deck games from every scripted card, ~92,000 "offered as playable" probes, `cardcheck`, 100 recorded games replayed, `theoryqa` (1,696 decks built for all 58 legends).
- **Deck import**: 204,000 mangled deck codes, text lists and TTS lists (`import_fuzz`).
- Every screen looked at in screenshots at the smallest window size (1120×740).

## Bugs found and fixed
**Multiplayer** (each with a test, mostly found by the bad-network soak):
- After a drop, a resync could drag a joiner who had gone back to the lobby into the old finished game, or count a finished game a second time.
- A match start lost in a drop left the joiner in the lobby while the host waited. The host now resends the (numbered) match start on every reconnect.
- When the host went back to the lobby, a "ready" the joiner had already sent was forgotten.
- The host finishing a match and going back to the lobby while the joiner was one move short left the joiner stuck. The host keeps the last game to resend.
- The kept game from one match could be taken for game 1 of the next match and counted again. Resyncs now carry the match number.
- A concession lost in a drop, when the conceder had already left to the lobby, left the other side stuck in the game. Concessions are tagged and resent until they're through.
- Two players conceding at once each recorded the other as the winner, and a concession crossing a game-winning move gave different results. The host settles both, and the joiner corrects its score.
- A joiner reopening the app mid-match had no way back into it. It now catches up (score, battlefields, its deck, picks), including three edge cases the soak found: no sideboard, a lost first-player choice, and catch-up arriving after another drop.
- While the host still held a crashed joiner's connection (up to 20 s), a quick rejoin failed with "couldn't reach". The host now accepts connections at all times, and a rejoin takes over at once.
- A deck the host refused was only explained on the host's screen. Now the joiner hears why and is un-readied.
- A bad code left you on a status screen until you pressed Leave. Now you go straight back to Join with the reason, and the code is kept.
- Chat history had no limit.

**Replays**
- Replays saved from the joiner's seat were shown from the host's seat.
- Leaving that viewer by its Menu button kept you in seat 1, so your next game against the AI crossed seats, names and prompts. Outside a friend session and the viewer you're now always seat 0.

**App**
- **`cargo test` read and wrote your real `decks.json` and meta-cycle file.** Tests that delete decks could have removed saved decks. Test data now goes to a temp folder, like replays already did.
- After deleting decks, theorycraft's Play/Edit could point at a different deck (or past the end of the library, which crashed the menu).
- A finished game could go uncounted if Next game came in the same frame (not reachable by clicking, but now impossible).
- The battlefield-pick hint was clipped at small window sizes.

**Engine**
- Importing a list with `0 <champion>` wrapped the count to about 4 billion copies, and TTS export then ran out of memory. A pasted huge count did the same. Counts are now 1–99.
- A real card that became a copy of a token (Shady Spectacles copying a Recruit) vanished when it died instead of going to the trash. Found as a card-count break in one game in 3,000.
- Offered, then refused when played: Hextech Gauntlets' equip offered units you couldn't pay for, Blade of the Ruined King's equip was offered with only one unit, and Smoke and Mirrors from Hidden couldn't be played at all. Per 811.1.d.2, its second unit ("at a different location") is chosen freely. Resonating Strike from Hidden now uses that battlefield.

## Judgment calls (worth a second look)
- **Hidden targeting** (Smoke and Mirrors, Resonating Strike): this follows 811.1.d.2's exception ("unless it explicitly restricts targeting in such a way that makes this impossible"), as worded on an unofficial rules mirror. Check it against the official Core Rules.
- **A card copying a token stays a card**: this is the mirror image of the existing LeBlanc ruling (a token copying a card stays a token).
- **A joiner reopening the app mid-match** is put back into the match, rather than the match being called off.

## Known limits
- If the host's app closes, the match is over.
- Two people joining with the same code would keep taking the connection from each other. Only send the code to one friend.
- Untested here: two different home networks and the relay path (the sandbox has no internet), and the Windows build.
- "Combat opens at the start of a turn" (49 games of 5,500) is always Orianna animating a gear or Iascylla pulling a unit in. Both are correct timings.

# Pass 7: stats, goldfish, collection, meta updates (Dec 3, 2026)

New features, each with its own tests, then the UI fuzzer and the import fuzzer widened to cover them.

## What was checked
- **Goldfish:** the opponent never plays a card or puts anything on the board across full games; a win by holding at the start of your turn counts that turn (this was off by one at first); the same seed gives the same speed test on 1 or 2 threads; results survive a round trip and ignore the deck name and battlefield order. All 20 meta decks and both starters speed-tested at 60 games (Normal: about 2 ms a game; Hard: about 1 s, so the speed test uses Normal).
- **Collection:** list, code, TTS and CSV/TSV shapes (with a title line before the header), foils and alt arts merged, tokens skipped, unknown lines reported. Missing cards with and without runes in the export. Owned-only theorycraft: the built list and the tuned list never exceed what you own, a too-small collection gives a clear error, owned battlefields come first. 100,000 mangled exports.
- **Meta updates:** proposals ranked by placings, illegal lists skipped, best list per legend; install, revert, reload at start; deck picks follow their legend to its new rank; the cycle restarts.
- **App:** goldfish from the library, again going second, back to the deck; a real match afterwards isn't a goldfish game; speed test start, one at a time, stop early (not kept); collection paste, save, reload, clear (two clicks); the meta update screen and its approve/revert. The UI fuzzer now also jumps into goldfish games and the meta preview, and puts the bundled meta back after each seed.

## Bugs found and fixed
- A goldfish win by holding at the start of your turn was counted as the turn before.
- A goldfish game left on the menu kept its flag when a match setup started (the fuzzer caught it).
- After a meta update, the AI's deck pick fell back to a starter: meta decks are named by rank, so they're now followed by legend.
- At the smallest window, the deck list's NEED chip ran into PLAYABLE, and the meta group label ran under the Update button.

## Known limits
- **Runes export:** checked against a real one afterwards (447 lines, `x4 - OGN-001 / Name`, foils marked `F`, alt arts `OGN-162a`, overnumbered `OGN-302*`). Every line read, with no changes needed. Four lines had misspelled names; the code decides, so they still landed on the right cards. It's kept as a test (`tests/data/runes_export.txt`).
- **The live riftdecks.com read and TCGplayer prices weren't reachable from the test machine.** The meta update was tested with made-up tournament lists built from the bundled decks, and the cost to finish a deck shows "no prices loaded" here.
- Goldfish speed is the Normal AI's speed. Use it to compare lists, not as a clock for your own play.

# Pass 8: the new features, again (Dec 3, 2026)

Focus: stats, goldfish and the speed test, collection, meta updates. Rule this round: fix everything, note the calls made.

## What was run
- **Goldfish:** 22,000 speed-test games (every meta deck and both starters, 1,000 each): none stalled, none unwon. Stalled games are now counted separately from slow ones. The two fastest wins (LeBlanc, your turn 4) were checked by hand: Windswept Hillock's Ganking lets one unit conquer both battlefields, and the one it leaves goes uncontrolled (323.5), so it conquers both again next turn. Legal.
- **In-app goldfish** for every library deck, going first and second (44 games through the real game loop): the goldfish never put anything on the board, and every replay rebuilt to the same end.
- **Collection reader:** every card in the catalog in 10 list shapes (name, code, Runes `x3 - CODE / Name`, foil `F`, lowercase, CSV...) reads back as itself; the real Runes export; UTF-8, UTF-8 with BOM, and UTF-16 files; 100,000 mangled exports.
- **Meta proposals:** 1,000 rounds of random tournament lists (meta lists with cards swapped, counts changed, battlefields or legends dropped, odd placings): every proposal ranked, one list per legend, legal, ban-free, weights matching the placings, and installable.
- **App:** a smaller (10-legend) meta keeps your own decks and picks; a broken saved meta update; friend Bo3 stats from both seats; scrolling limits; frame times (under 1 ms on every new screen). The UI fuzzer now also starts with a full collection and speed results loaded and can open the collection box with a real export: about 40,000 random steps over the round. 260 bad-network friend matches with app reopenings.

## Bugs found and fixed
- **Meta proposals kept lists with banned cards.** Bans are only a warning in deck checks, so they weren't caught; they're now checked directly.
- **Goldfish replays could push your real replays out.** Both shared the 50-replay limit, so a run of goldfish practice deleted older AI and friend games. Goldfish now has its own limit (20).
- **A friend's Bo3 could split in two in their stats** if they reopened the app mid-match: their side started a new match id. The host now sends its match id, so both sides log one match (older builds still connect). Stats also group a match by seat, so two apps on one machine don't merge.
- **Stats split a meta deck's games after a meta update**, because meta decks are named by rank ("Meta #4 Kai'Sa"). Stats now drop the rank ("Meta Kai'Sa").
- **The meta update screen rebuilt its proposal every frame** when some riftdecks lists couldn't be read (it compared the list count with the readable count). It now also says how many were readable.
- **A broken saved meta update** warned at every start and couldn't be undone from the app. It's now moved aside (`meta_update.bad.json`) with one warning.
- **"Only cards I own" stayed on after clearing the collection**, and the next run silently used every card. Clearing turns it off.
- **Token cards in an export** (Recruit, Sprite, Gold...) were reported as lines that didn't match a card. They're now counted and left out.
- **Scrolling past the end of a list stored up "dead" scroll** on the deck library, stats, meta preview, builder, theorycraft and sideboard screens: scrolling back up did nothing for a while. Every list now stops at its end.
- **The game log stayed open, invisibly, after leaving a game with it open**, so the first Escape on the next screen seemed to do nothing.
- **A click outside the collection or deck import box threw away a long paste.** Outside clicks now close the box only when it's empty.
- **Stats could keep a duplicate** of two games that started in the same second (sorted by the wrong key before removing duplicates).
- Small: theorycraft's legend ranks now follow a meta update; after an update, the cycle-off notice is accurate; the collection box says what saving replaces; the "own n" badge is shorter; RB_AUTOPLAY works in goldfish.

## Judgment calls made
- Goldfish replays are capped at 20, separately from the 50 real games; starred ones are always kept.
- Meta decks are grouped by legend in stats across ranks and lists ("Meta Kai'Sa"), not by exact list.
- Tokens in an export are left out of the collection, with a count in the box.
- A paste box with text in it ignores outside clicks (Cancel or Escape still close it).

## Known limits
- The live riftdecks.com read and TCGplayer prices still weren't reachable from the test machine; meta updates were tested on made-up lists built from the bundled decks.
- Match ids in friend games line up from this build on. A friend on an older build still gets their own id.

# Deck pulling: riftdecks.com refuses the app (Dec 3, 2026)

**Report:** the Deck Builder's tournament decks didn't load: "riftdecks.com refused the request (403)".

**What it is:** riftdecks.com sits behind Cloudflare, which answers apps (anything that isn't a real browser) with a browser check or a 403. Its robots.txt also warns off scrapers building competing services. The app was already sending a browser-like user agent, so this is a deliberate block, and the app doesn't try to get around it.

**What changed:**
- **Piltover Archive is now the first source.** Its robots rules allow reading the deck list pages and deck pages. Every deck page has the deck's code in its Build link; the app finds it by trying long runs of code letters until one imports as a playable list, so a redesign of the page doesn't break it. Checked on a real page: its code (273 characters) decodes to exactly the list the page shows (Kha'Zix, Voidreaver; 40 cards, 3 battlefields, 12 runes, 10 sideboard), with no import problems. That page is kept as a test.
- **riftdecks.com is still asked, once, honestly.** On a refusal the app stops there and says why ("asks for a browser check (Cloudflare), which apps can't pass (403)"), instead of trying four more pages.
- **A source test** in the builder (Test): a list page and a deck page per source, with a copyable report (status codes, server, timing, Cloudflare check).
- **Meta updates** take tournament lists from both: every riftdecks.com list, and Piltover Archive lists whose title gives a placing ("1st", "Top 8", "#7", "Best of" counts like top 32). Community lists without a placing don't count toward the ranking.
- Requests now report the real status instead of a generic error, plus "no internet / DNS" and "no answer in 30 s" cases.

**Tested:** the whole read offline with a stand-in for the network: riftdecks refusing with a Cloudflare check (one request, reported) while Piltover works; Piltover not found while riftdecks works; both failing (both reasons shown); the quick test's request count; placings from 12 real-style titles; links in plain HTML and in escaped embedded data.

**Not tested here:** live requests. This machine can't reach either site, so the real test is the Test button on your machine.

# Top deck for every legend (Dec 4, 2026)

**Asked for:** a top deck for every legend, in a new "Top decks" group next to the meta decks. "Top" means the newest legal Best-of: the latest event's Best-of for that legend, falling back to older events when it's missing or now illegal. A legend with no Best-of gets the most-viewed community list from Piltover Archive, marked as community. The pull is built into the app, plus a button to re-pull after new events.

**How the pull was made:** Riot's Top Decks articles on playriftbound.com (robots allow all), found through its site map. There are 12: European Championship (Stuttgart, Nov 11), Los Angeles (Sep 30), Singapore (Sep 9), Barcelona (Aug 26), Hartford (Jun 24), Utrecht (Jun 17), Vancouver (Jun 4), Sydney (May 21), Atlanta (May 1), Lille (Apr 22), Vegas (Mar 4) and Houston (Dec 11, 2025). For each legend I went newest first. A Best-of was taken only when the engine imported it cleanly with no rule errors and no banned card, sideboard included. Every list in the bundle was re-checked by `examples/top_build.rs`, and the `rb_engine::top` tests check every legend again on each run.

**Result:** 30 Best-of lists (Stuttgart 5, Los Angeles 13, Singapore 3, Barcelona 1, Hartford 3, Vancouver 1, Sydney 2, Lille 2) and 28 community lists.
- **The Nov 23 bans** knocked out most recent Best-ofs. Zhonya's Hourglass, Stellacorn Herder, Star Spring, Dazzling Aurora, Baited Hook, Emperor's Dais, Brynhir Thundersong and Rhasa/Nocturne were in nearly every Best-of for those legends at every event.
- **Older events** also run into the July bans (The Arena's Greatest, Aspirant's Climb) and the September bans (Stacked Deck, Ekko Recurrent).
- **The new Radiance legends** (Riven, K'Sante, Jarvan IV, Seraphine, Ziggs, Ekko, Mordekaiser) have no legal Best-of anywhere.
- **Community lists** are the most-viewed legal list among Piltover Archive's trending pages (pages 1 to 23). The deck code came from each page and was checked against the page's own list for 12 of them (identical every time). Three top picks turned out illegal after all (Ekko, Leona, Teemo, still using banned cards), so the next most-viewed legal one was taken.

## Bugs found and fixed
- **The ban check ignored the sideboard.** A banned card in the sideboard now counts (it can't be registered there either). No pick changed.
- **Riot's list layout didn't import:** "Legend: X" with the card on the label line, and the "Rune Pool:" heading. Both now import. So do a dropped plural s ("Trapping Ground" for Trapping Grounds) and punctuation slips ("Hunter's Circle" for Hunters' Circle, "Sona Harmonious").
- **The library's sideboard counter turned red above 8**, while the deck check (TR 601.1.c.1) allows 10. Now red above 10.
- **Piltover Archive titles with emoji or 【】 brackets** showed as boxes. They're cleaned for display, here and in the deck builder.

## Judgment calls (worth a second look)
- **The European Championship's Best-ofs count as the newest event,** though it isn't a qualifier. Many of its legends had one player (rank 1 of 1).
- **Riot's Best-of section sometimes leaves out a rank-1 finisher who made top 8** (LA's Master Yi, Wuju Bladesman). I counted rank-1 finishers from the top 8 too. The re-pull does the same.
- **"Most viewed" is the most viewed among the trending pages,** because Piltover Archive's robots rules forbid sorted and filtered searches. For Poppy, Garen, Teemo and Ekko the best legal lists found were far down (136 to 2.0k views).
- **The app's re-pull picks community lists in trending order** (first legal one per legend among the decks the builder reads), not by views: the deck list pages' layout for view counts isn't something the app reads.

## Known limits
- The re-pull's reader was built from a description of Riot's page layout (one table per deck, labels in bold, one card per line) and tested on articles built in that layout. It hasn't been run against the live site from here (this machine can't reach it).
- Lists are as Riot and the authors published them; a few legends' best legal list is old (Lille, April) because every newer Best-of uses a banned card.

# Theorycraft plays the Hard AI (Dec 4, 2026)

**Asked for:** theorycraft always tests against the hardest AI. Choices made with Caleb: Hard pilots your deck too, Hard for everything (tuning as well as the final test), 20 games per meta deck.

**Measured first** (meta decks, one core here): Normal vs Normal 0.02 s a game, Normal vs Hard 2.4 s, Hard vs Hard 4.7 s (7.7 s in the app on this machine's single free core).

**What changed:**
- Every theorycraft game is Hard vs Hard (`Settings::level`, default Hard; the report and the matchups heading say which AI played).
- Tuning choices are Off / 5 / 15 / 30 min (were Off / 30 s / 90 s / 5 min): a tried swap is 80 Hard games, about a minute on 8 cores, so 30 s would never finish one. Default 5 min.
- Tuning keeps to its time: the clock, Finish now and Cancel stop play mid-game, and a game or comparison cut short doesn't count (before, the check was between games, and a stop during a swap's confirmation could keep the swap on half the games).
- The progress line shows seconds per game when games are slow, and the time left once the final test is running; the bar fills by the clock while tuning. The setup line reads "Hard vs Hard AI · 800 test games · 7 threads".
- Bo3 between-game decisions (sideboarding, battlefield picks) still use quick Normal games, so the wait between games stays short.
- Theorycraft's starting-list notes now name the right site for web lists (they said riftdecks.com for Piltover Archive lists too).

**Tested:** Hard is the default and the app's level; one full Hard game counts; a Cancel lands inside a Hard game and stops in under 3 s without counting it; a 2 s tuning budget on Hard ends in time with no swap tried; a real 20-game Hard final test from the command line; the app running a Hard tune (screenshot).

**Found by the full test run:** the goldfish test (every library deck, both seats) failed on Top: Ekko. Two reasons, both from Ekko's cards, not the AI change:
- **Card Sharp offers each opponent a Gold token, and the goldfish accepted** (its prompts went to the AI). The dummy now turns down every optional offer and optional pick.
- **Promising Future makes each player play a unit**, so the goldfish can end up with a unit through your card. That's the card working, so the test now checks the goldfish never plays a card by itself, instead of checking for an empty board. A new engine test plays 40 seeded goldfish games with the Ekko list (Card Sharp comes up) and checks both.

**Known limit:** on few cores, runs are long. With one free core, the starting list's 80 tuning games alone take about 10 minutes, so 5 minutes of tuning tries nothing there.

# Theorycraft from a saved deck, longer tuning (Dec 4, 2026)

**Asked for:** run longer tests in the app, and start from a saved deck. Choices made with Caleb: any library deck can be the start (imports, starters, meta, top); tuning may change everything but locked core cards and the Chosen Champion; tuning up to overnight; a games-per-swap setting of 4, 8 or 16.

**What changed:**
- A **Start from** tab lists every library deck in the library's groups, under a "Closest list it knows" row (the old automatic pick, still the default). Picking a deck sets the legend to its legend (core cards that don't fit are dropped, with a toast). The setup column shows the starting list, with an × to go back to automatic. Choosing a different legend lets the deck go, with a toast. Decks without a legend you can build around can't be picked.
- The engine's `build_from` / `run_from` start from exactly that list. A legal 40 goes in unchanged; the final test compares the tuned list with it. The sideboard and card printings come back on the result. Saving names it after the deck ("Top: Jinx tuned (51% vs meta)", or "tested" when tuning didn't win).
- Tuning time: Off, 5, 15, 30 min, 1, 2, 8 h (the chips read 5M … 8H to fit seven in the column). Games per swap: 4, 8, 16 per meta deck, beside the final-test sizes. A line under the settings says what a swap costs ("Each swap tried: 80 games, more if it looks better."), or, for 1 h and up, "Leave the app open. It keeps the PC awake."
- While a run goes, the app keeps the computer from idle sleep (Windows: `SetThreadExecutionState` on the run's thread; macOS: `caffeinate`; Linux: `systemd-inhibit`). The helper runs `cat` on a pipe only the app holds, so it ends with the run, or with the app if it crashes.
- `short_time` says "8 h" rather than "8 h 0 min".
- The command line's `--list` now really starts from the list. Before, it was only added as one more source, and the legend's meta list outranked it.

**Tested:** every legal, playable bundled meta and top list (40+) comes out of the builder unchanged; a short list is filled to 40 around what's there; core copies win over the list's; a list with no legend is refused; a no-tuning run from a list with a sideboard returns the same main deck and the sideboard, and names the list. In the app: the tuning and per-swap choices reach `Settings` (and out-of-range picks stay in range); picking a top deck for another legend sets the legend and drops a core card that doesn't fit; a legendless deck and an index past the library change nothing; a run from the deck starts from exactly it; saving uses its name; going back to automatic marks results old and picking the deck again clears that; choosing another legend lets the deck go. The keep-awake helper ends within 400 ms of the run ending (Linux). Screenshots of the Start from tab at 1480×920 and 1120×740, the 8 h setting at 1120 and a run's results.

**Not tested here:** the Windows sleep request (no Windows target in this sandbox; it's a single documented kernel32 call) and the macOS helper.

# Sound effects, free-for-all and 2v2 (Dec 5, 2026)

**Asked for:** sound effects, FFA and 2v2. Choices made with Caleb: friends can play online too (AI fills empty seats); each seat gets its own deck (random meta/top by default) and AI level, with the official table rules enforced; sounds made in code, replaceable by your own files; everything in one delivery.

**Rules checked first** (Core Rules sections 489-491, 342-348, 432, 471-474, 651-652): Skirmish 3 players / 8 points / one battlefield each; War 4 players / 8 / the first player's battlefields out; Magma Chamber 2v2 / 11 shared points / teams alternate seats / scoring once per team per turn / teammates can't share a legend or battlefield / Master Yi, Wuju Bladesman banned; combat only ever between two players; focus and priority pass in turn order; first player skips the first draw and the last player channels an extra rune; conceding a free-for-all removes the player and play continues.

**Engine:** `Mode` and team helpers; N-player setup, turn order, passing, scoring, final point, winning (more points than every other team at or above the target, or last left); `bf_open` keeps combat between two players; "choose an opponent" prompts on the 40-odd cards that name one (Ashe, Mindsplitter, Sabotage, Kharox, Call to Battle, Angler Wyrm, Walking Roost and others), "each opponent" cards loop over everyone (Shard of Undoing, Card Sharp, Blind Fury, Drakehound Packmaster, Party Favors, King's Edict, Brynhir, Cataclysm); enemy checks are team-aware; `Action::Concede`; replays with a mode. 1v1 is unchanged: the RNG order is kept and all 149 earlier engine tests pass untouched.

**AI:** any number of seats (`ai_step_with` takes one policy per seat); attacks the leader's battlefields first; reinforces against the biggest single threat; evaluates against the opponent closest to winning (a teammate's board counts half); determinizes every other player's hidden cards; answers "choose an opponent".

**App:** the table screen (mode, who goes first, seats with deck and AI level, random AI decks, the rules for the mode), the multiplayer board (other seats along the top in their own colours, control by name, CLOSED battlefields, team labels, 11-point track), table game over (team wins, everyone's points), concede, replays list and viewer for tables. Online: host a table, friends join with the usual Join, seats, decks, ready, host-run game with digests and resync, reconnect, hand a gone friend to the AI. Sound: 18 synthesized sounds, volume bars and mute on the menu, mute in the game's side panel, your own files in the `sounds` folder.

**Tested:**
- Engine (`tests/multi.rs`, 11 tests): setup for each mode and seed; first-turn draws and runes and turn order; 2v2 shared points, once-per-team scoring, a teammate's units closing a battlefield, a team winning at 11; the two-player combat limit; Mindsplitter asking which of three opponents; conceding (FFA removal and play on, the last opponent leaving, 2v2 team loss, the active player conceding mid-turn); the final point needing all three battlefields; multiplayer replays playing back to the same position in every mode; the 2v2 table checks; 18 AI games per run (240 with `QA_MULTI_SEEDS=80`) checking no three players at a battlefield, no teammates sharing one, and equal team points; the Hard AI at a 4-player table.
- App: a whole Skirmish against the AI from the menu (deck chosen for a seat in the library, ~280 moves, sounds played), 2v2 concede losing for the team, a War where you concede and the AIs play on to a winner, 2v2 teammates on the same legend blocked until RANDOM AI DECKS; an online War with the host and two friends in memory (lobby, decks, ready gate, ~350 moves, all three apps ending on the same position, a friend's copy deliberately broken and resynced, back to the table together); a real local table connection (two friends, one-to-one and broadcast messages, a third told the table is full, a dropped friend reconnecting as the same friend without a stray "left"); the UI fuzz now jumps into table setups and table games too; sounds: every synthesized sound fits (length, level, quiet ends), a wav file replaces one and a broken file falls back, mute/volume/repeat limiting.
- Screenshots at 1480×920 and 1120×740: table setup (FFA and 2v2), a four-player board, a 2v2 board, the menu's new format.

**Not tested here:** hearing the sounds (no audio device in the sandbox; the device path is rodio's default sink); an online table between two real PCs over the internet (the local iroh test covers the code path); macOS/Windows audio backends.

**Known limits:** no chat at a table; the 2v2 "invite your teammate to act on your turn" rule isn't there (teammates act when priority or focus reaches them, as in a chain or showdown); a conceded player's battlefield stays with its abilities instead of becoming a blank token battlefield; burn-out points go to the opponent furthest behind rather than being chosen; "friendly" vs "you control" in 2v2 is read from each card's text.

# Card choices, readable cards, deck fetching, less text (Dec 6, 2026)

**Asked for:** clean up every card interaction and show the cards whenever a choice comes up; check the rules on champion cards ("I don't think you can keep using it after it loses a showdown"); overhaul the broken deck fetching; much more polish with less text; card text easier to read on hover; then a full round of QA. Choices made with Caleb: the cards go in the pop-up (not only on the board); replacements for helper text are short labels with details on hover; the whole fetch layer gets rebuilt with a source test; a returning champion is treated as a bug to find.

**Champion rules.** Core Rules 103.3.a.1 and 108.3.c-d: the Chosen Champion starts in the Champion Zone and is played from there like a card from hand; once it leaves it can't go back unless an effect says so, and only into an empty zone; a killed unit goes to its owner's trash (108.2.b). Nothing stops a champion that survived a lost combat from staying in play (losing attackers are recalled to base, 468.3). The engine already did all of this. To look for the reported bug, `examples/champwatch.rs` follows every Chosen Champion through AI games: 600 games (300 with Caleb's Teemo list) found no champion going back to its zone and none leaving the trash on its own; every return was a card that plays units from the trash (Glasc Mixologist, Tail-Cloaked Matriarch, The Harrowing). **Bug found:** those free plays logged "plays LeBlanc (ignoring its cost)" with no hint of where the card came from, so a revived champion looked like it came back by itself. They now say "plays LeBlanc from the trash (ignoring its cost)". Tests: a dead Chosen Champion stays in the trash and can't be played again; a free play out of the trash says so.

**Choices.** One pop-up for every prompt (`app/prompt_ui.rs`): the asking card readable on the left (the engine now tracks it, `Game::ask_src`), the options as real cards: units with their place and current Might and damage, gear, spells on the chain, battlefields and your base, hand cards to discard, the opening hand, and Neeko/Fallen Feline lists of names shown as the cards. Pointing at an option shows it in the reader. Prompt titles name the card and the instruction is one line ("Void Seeker" / "Deal 4 to a unit at a battlefield").

**Readable cards.** `draw::card_reader`: art banner, cost and Might gems, name, type and tags, then the rules text at reading size with keywords in gold, costs spelled out in their domain colours and reminder text quieter. A unit on the board also shows its current Might (green up, red down), damage and statuses. It replaced the small card scan in the game's and the replay's side panel, the deck library, the builder, the sideboard screen and the trash/banished piles.

**Deck fetching.** Checked against the live sites (read-only, through the allowed pages): Piltover Archive's deck list now links decks as `/decks/<uuid>` instead of `/decks/view/<uuid>`, so the old reader found no decks at all: **this was the break.** Rebuilt: both link styles, links inside embedded data, the code from the deck-builder link first, a fallback that reads the list from the card pictures, an honest user agent (no browser disguise), one retry after a timeout or a 502-504 (never after a refusal), a failed daily read tried again an hour later, offline errors as sentences, Bologna-style article names on playriftbound.com, and byte-safe lowercasing (a player name with "İ" could throw the article reader off). New: paste a Piltover Archive deck link (or deck-builder link) into Import deck. The source status is one chip per site with the details on hover.

**Less text.** Explanations moved into hover tips (`Frame::tip`) on the menu options, theorycraft, battlefield pick, table setup, friend screen, collection box, deck library, builder, meta and top-deck updates, replays; side-panel hints cut to a few words ("Your turn", "Respond or pass"); "Legal and fully scripted. Ready to play." and similar lines removed where a chip already says it.

**QA round:**
- Full suite: 163 engine tests and 70 app tests pass (1 ignored, the long Hard-AI soak).
- **Bug found (tests):** the UI fuzzer's "your seat is You" check fired on a hosted online table, where every seat carries its player's name. The trimmed screens moved buttons, so the fuzzer's random clicks found that path for the first time. The check now skips online tables.
- 500 AI-vs-AI games (`sim`): none stuck or unfinished. Multiplayer sweep with `QA_MULTI_SEEDS=80`: 240 games in every mode, invariants hold. Card-script fuzz, 400 random-deck games: 0 panics, 0 stalls. Goldfish sweep (`examples/gfwatch.rs`, ~500 games over every bundled list): the goldfish never plays anything you didn't force.
- **Bug found (tests):** the app tests' game driver answered a prompt meant for the goldfish whenever you also held priority, so with some seeds the goldfish "played a card by itself" and the goldfish test failed now and then. The driver now lets a pending prompt decide whose move it is.
- **Bug found:** the unit picker could crash when an option was an ability or trigger on the chain (it looked the item's name up as a card). It now shows the source card.
- **Bug found:** the sound button sat on top of the reader's Might gem; the reader starts below it.
- Prompts, reader, tips and trimmed screens checked in screenshots at 1480×920 and 1120×740 (`RB_SCENE=prompt_*`, `prompt_board`, `RB_HOVER` to pose the pointer).
- Fetch: offline tests for the new link format, picture fallback, pasted links, article names, the "İ" case and error sentences. The live sites can't be reached from the sandbox's shell, so the app's own requests weren't run against them here; the page layouts were checked by reading the pages directly.

**Not tested here:** fetching from your PC against the live sites (please press Test in the builder once); card art (the sandbox draws frames, not scans).

# AI across the board (Dec 6, 2026)

**Asked for:** improve the AI across the board; Hard should think about what might be in your deck and plan 2–3 turns ahead. Choices made with Caleb: about 1 s of thinking for Hard; it infers your list and reads your plays (no more knowing your exact list); Hard upgraded in place; also smarter combat for Normal, better mulligans, a beginner-like Easy and better hidden-card play.

**What changed:** `belief.rs` (fair guesses: your list from your legend, shown cards and known lists; your hand weighed by how your last turn ended), every look-ahead plays in guessed worlds (Normal's too), Normal plans the rest of its turn and mulligans by trying options, Easy has beginner habits instead of random skips, hidden token spells and Equipment get flipped into losing fights, Hard searches with successive halving for about 0.8 s, and the app lets the AI think during its reading pause. Numbers are in docs/AI.md.

**Results:** Normal 58.1% ± 1.8 against the previous Normal (3,040 games); Easy 21.5% ± 2.1 against the new Normal; Hard 68.1% ± 7.2 against the new Normal (it was 63.7% with the old search, same games) and 53.8% ± 7.7 head to head against the previous Hard, which knew the opponent's exact list. Caleb's Teemo list: 38.7% vs 36.3% with hidden-card flips (300 games each).

**Checks:** full suite passes (166 engine tests, 70 app tests, 1 ignored). New tests: a meta list explains its own cards best and a card it doesn't run counts against it; the champion's zone copy isn't a missing card; changing the opponent's real hidden cards doesn't change the guesses (no peeking); a quiet turn with runes up makes a held reaction likelier. Batch tools (theorycraft, speed tests, compare, replay checks) use `Policy::quick`, a fixed-work Hard, so their numbers don't depend on the machine or on how busy it is.

**Tried and dropped:** cheapest winning attack group (changed 2 decisions in 4,219), respecting facedown cards and open runes in combat forecasts (no effect), two fixed mulligan rules (slightly worse), Hard planning its own future turns with Normal's look-ahead inside its futures (61.3%: fewer futures fit), a work-count budget instead of a time budget (worst case 9.8 s).

**Not done:** the benchmark think times were measured in this sandbox; on a desktop PC Hard should search more in the same 0.8 s (stronger) or the same amount faster.

## Dec 9, 2026 · Sealed League

- Engine (`sealed.rs`, 9 tests): pack layout and set membership, about 6 Epics a 24-pack box, the AI builds a legal deck from 40 random 10-pack pools, the Sealed rules (4 domains, copies over the pool, 24 cards, no Legend/champion is legal), the extra card with no Legend and no champion, 12 sealed AI-vs-AI games play out, a full run ends at 3 losses with 10 + matches + wins packs and round-trips through JSON, battlefield copies play once a match, and the AI's build beats a random pile of the same pool (at least 60%).
- App: `a_sealed_league_runs_through_the_app` drives a run from the menu (open, build, game 1 loss, next game, rebuild between games, game 3, prize packs by set, concede on two clicks, a real game against a sealed deck, save and load). The random-input crash hunt now jumps into every league scene too.
- Screens checked at 1480×920 and 1120×740: new run, pack reveal, builder, hub, prize sets, battlefield pick with 19 pool battlefields (3 rows), run over, and a game with no Legend or champion (blank legend shows, 6 cards on turn 1 going first).
- Full suite: all pass (desktop 71 + 1 ignored).

## Dec 9, 2026 · Pack opening

- `a_pack_tears_open_and_thumbs_through`: tear (sound), still tearing halfway, open after the animation; 13 flips one click each and nothing past the end; the flip sound and every Rare/Epic chime go off; Space moves on to a sealed next pack; Reveal all tears and flips the lot by itself; a click mid-tear skips the animation; Open all packs lands in the builder with every pack in the pool. Each state drawn at 1480×920 and 1024×640.
- `every_sound_is_made_and_fits` covers the five new sounds (peak, length, quiet ending).
- Screens checked at 1480×920 and 1120×740: sealed pack with the hint, mid-drag tear, the stack rising out, a card mid-flip, a Rare landing with the Epic's purple glow next on the stack, the foil Epic with its shimmer, and the finished pack with its summary.
- Full suite: all pass (desktop 72 + 1 ignored, engine 65).

## Dec 13, 2026 · Client shell (menu redesign)

- `the_section_bar_goes_everywhere`: each of the seven tabs, clicked where it's drawn, opens its section and is the lit one; the builder is under Decks and leaving it from the bar closes it; choosing a deck for a side belongs to Play; under the import dialog the bar can't be clicked, and leaving closes the dialog; the league builder keeps its deck when you leave from the bar; the bar's mute works on any page; a game has no bar.
- `button_labels_read_in_title_case`: capitals become Title Case, with AI, TTS, FFA, Bo3, 2v2, "vs" and mixed-case names kept.
- Random-input crash hunt: the bar made the friend lobby easy to reach, and a run that hosted there and then jumped to a goldfish game (a jump skips Leave) tripped the "goldfish inside a match" check. The jump now leaves a friend session first, the way the Leave button does. 6 more seeds after the fix.
- Screens checked at 1480×920 and 1120×740: Play, Deck Library (and with the import and collection dialogs open), the builder, Theorycraft (Core Cards, Start From, Results), Stats (empty), Replays (empty), Play a Friend, the free-for-all table, Sealed League (new run, hub, builder, prize sets, pack opening), meta and top-deck updates. In-game screens checked for the new button labels: the board with damage assignment, the Bo3 battlefield pick.
- Full suite: all pass (desktop 74 + 1 ignored, engine 65), and the crash hunt for seeds 3–8.

## Dec 13, 2026 · iPhone

- **iOS build:** can't compile or link for iOS here (no Apple SDK or iOS standard library download). The whole app, with every dependency (wgpu/Metal, iroh, ring, cpal, objc2-ui-kit), type-checks for `aarch64-apple-ios` with a source-built std and stub SDK headers, with no errors or warnings. The Xcode side (`ios/`) is checked for syntax only: `build.sh` (bash -n), `Info.plist` (plistlib), `project.yml` (YAML). The first real build is on a Mac.
- `random_touch_on_a_phone_never_breaks` (new): taps, holds, swipes, typing, Paste and turning the phone at 393×852, 852×393, 375×667, 667×375, 440×956 and 956×440 with notch and home-bar insets, jumping into games, matches, goldfish, the builder, import, the collection, the league (every view), Theorycraft (every tab and results), the tables, meta and top-deck updates and Play a Friend. It also checks a phone-sized window never draws a desktop layout and no tap target ends up off screen. Seeds 1–8.
  - Found and fixed: the mulligan and other card-choice pop-ups asked for at least 460 points of height, which a sideways phone doesn't have (a panic). They now fit the space there is.
- Screenshots at 393×852 and 852×393 (some at 375×667): Play, the board, damage assignment, a unit pick, the mulligan, game over, the drawer, the log, the trash and banished piles, the rules, the deck library, an open deck, import (with Paste), the builder's three tabs, Sealed League (new run, hub, prize sets, pack opening sealed and opened, the pool and deck tabs), Theorycraft (Setup, Legend, Cards, Results), Replays (list and viewer), Stats with 46 games, Play a Friend (both sides connected over the local link, host upright and guest sideways), the free-for-all and 2v2 tables, meta and top-deck updates.
- Desktop unchanged: the deck library and league hub at 1480×920 and 1120×740 match the redesign.
- Full suite: all pass (desktop 75 + 1 ignored, engine 65), and the desktop crash hunt for seeds 3–8.

## Dec 13, 2026 · Daily puzzles

- **Every bundled puzzle still wins:** `every_bundled_puzzle_still_wins` replays all 678 solutions from their positions and checks each weekday list matches the schedule; `puzzles check` does the same from the command line (0 broken). `days_and_weekdays` covers the calendar maths (day 0 is Monday 7 Dec 2026, leap years, weekdays).
- **Mining:** about 2,600 Normal-vs-Normal games across the 74 meta and top decks gave 927 candidates; the build kept 678 (Mon 112, Tue 111, Wed 66, Thu 65, Fri 60, Sat 132, Sun 132). Dropped: positions where most first moves win, and any line that stops winning when the decks are reshuffled.
  - Found and fixed: the solver could recurse without end through free passes (a stack overflow in the miner). It now stops at 60 plies, and the miner runs on a 512 MB stack.
  - Found and fixed: one position held a miner for over 20 minutes (asking the Normal AI for its preferred reply at every node). Searches now take a time limit, and the in-app defender skips that ordering and stops after about 2 s.
- **App:** `puzzles_count_restart_fail_show_and_go_back` plays today's puzzle: you sit on the winning side and the Easy opponent has no cards; the solution solves it and marks the day with its tries; Restart puts the position back as try 2; ending the turn fails it without undoing the solve; Show Solution plays the line to the win; leaving returns to Puzzles with nothing left behind; a day whose solution you saw first doesn't count toward the streak; in Endless a solve scores and sets the best. `the_section_bar_goes_everywhere` now covers eight tabs. Both random-input crash hunts can jump into the Puzzles page, today's puzzle and Endless, and check that a puzzle never outlives the game screen.
  - Found and fixed: the board put you in seat 0 every frame, so a puzzle where you're the second player showed the wrong side. You now sit where the puzzle says.
  - Found and fixed: the goal banner covered units on the battlefields. It has its own strip now (in the control column on a sideways phone).
  - Found and fixed (layout): Endless labels overlapped on a phone; the day card's title ran into the legend.
- **Screens checked** at 1480×920, 1120×740, 393×852 and 852×393: the Puzzles page (empty and with a streak, a seen day and a tried day), a one-turn and a two-turn puzzle, their hand, the phone drawer, Solved, Not This Time and That's the Line.
- **iOS:** still type-checks for `aarch64-apple-ios` with no errors or warnings (chrono added).
- **Full suite:** all pass (desktop 76 + 1 ignored, engine 67), and both crash hunts for seeds 3–8.

# Pass 9: everything, desktop and iPhone (Dec 14, 2026)

**How:** the full suite; engine sweeps at ten times the usual size; a new automated layout audit of every screen at ten window sizes; screenshots of 38 scenes at 1480×920, 1024×640, 393×852 and 852×393; the random-input crash hunts for desktop and phone; damaged save files; and, for the iPhone, a full compile of the static library the Xcode project links (not just a type-check), with its undefined symbols matched against the linked frameworks.

## Bugs found and fixed

| Area | Bug | Fix |
|---|---|---|
| Engine | A game could hang for good: "move any number of units" effects (Emperor's Divide, Corrupted Dragon) kept offering a unit that couldn't move (Minotaur Reckoner: units can't move to base), and the AI kept choosing it. Found by the fuzz sweep (a game that never finished) and the invariant sweep (a stalled game). | Each such loop offers a unit once: Emperor's Divide, Corrupted Dragon, Azir, Bard, Tricksy Tentacles, Decree of Discord, Fox-Fire, Hexplosive Minefield. Test: `a_unit_that_cant_move_isnt_offered_again`. |
| Engine | Dominus's "[A][A]: Ready me" on Zed ran Zed's own first ability instead (or was refused), because both were ability #0 of the same unit. Found by the offered-then-refused sweep. | Given abilities are numbered from `AB_GRANTED`; older saved games still read. Test: `a_granted_ability_is_not_the_units_own`. |
| App | A prompt with more options than fit (Neeko's 60 legends, a deck search) ran off the screen on a phone and in a small window; the last rows couldn't be picked. | The cards keep a readable size and the grid scrolls (finger or wheel). |
| App | With the log, rules or a pile open over a prompt (or the phone's drawer), taps went through to the prompt's buttons underneath (e.g. Auto-assign damage). | An overlay covers everything under it. |
| App | Desktop: the 8th section (Puzzles) pushed "Play a Friend" under the sound control in a narrow window. | The bar drops "Practice" and steps the font down before anything overlaps. |
| App | Desktop, short window: Endless fell off the Puzzles page; the rules text ran under its buttons; Theorycraft's core-card list overlapped its settings. | The Puzzles column and the rules scroll; the core list hides when there's no room (the Core Cards tab has it). |
| App | "Played game 1" on a used battlefield sat over the card's rules text with words showing around it (phone and desktop). | The badge covers the whole rules strip. |
| App | Button and title case: "Change deck", "Quit match", "Rebuild first", "Import a deck", "Game log", "How this sim plays", "Your collection". | Title Case, as everywhere else. |
| iPhone | Leaving the app mid-game (a notification, Control Center, another app) ended the game's recording: the finished game was never saved and never reached Stats. | A snapshot is saved and recording carries on (`snapshot_live`). Test: `a_snapshot_when_the_app_leaves_keeps_the_game_recording`. |
| iPhone | The keyboard's Return key did nothing (no new line in the import box). winit sends it as the text "\n", which egui drops. | `vendor/egui-winit`, patched in the workspace, turns it into Enter. |
| iPhone | Opening the app would stop the music you were listening to (iOS's default audio session). | The Ambient category: sounds mix with your music and the silent switch mutes them. |
| iPhone | Apps built with the iOS 27 SDK (Xcode 27, current) don't launch unless they use the scene life cycle, and winit 0.30 doesn't: the app would have quit at launch. | `Info.plist` declares a scene (`RBSceneDelegate` in `main.m`), and `main.m` puts winit's window in it as the window is made. UIKit still posts the app-level notifications winit runs on. |
| iPhone | The Xcode project didn't link AVFAudio or libobjc, both of which the library needs (found by `--print native-static-libs`). | Added to `ios/project.yml`. |
| iPhone | The volume bars in the drawer and More were 11 points wide and overlapping, too small to hit with a finger. | Finger-sized targets that don't overlap. |
| Data | decks.json, replays, the meta cycle and puzzle results were written in place: closed mid-write (iOS can close an app at any moment), the file would be cut short. A damaged league.json or puzzles.json was silently replaced. | Written to a temporary file and renamed; a damaged league or puzzles file is kept as `.bak`, as decks.json already was. |

## Checked and fine

- Engine sweeps (after the fixes): 3,000 meta games and 6,000 random-deck games with invariants checked every step (0 panics, 0 stalls; the only note is the accepted Orianna showdown), 5,000 fuzz games over every scripted card (0 panics, 0 stalls), offered-then-refused over 34,364 decision points (0), 150 replays rebuilt exactly, every card played (1,064 clean, the same 23 that need a special setup), text checks (46 of 46).
- Puzzles: all 678 still win; the in-app defender answered 922 decisions along the solutions in 0.19 s at worst and always chose the solution's reply.
- Damaged save files (every file in the data folder filled with junk): the app starts on every screen, nothing panics, backups are made.
- Layout audit (`layout_audit`): after the fixes the remaining findings are by design: backdrops behind sheets, a card's − button on the card, rows half-scrolled out of view, and a few phone buttons 24–28 points tall that the 12-point tap slop makes 48 or more.
- iPhone: `librbapp.a` builds for `aarch64-apple-ios` (release, LTO); every undefined symbol is in a framework or library the project links.
- Screens: 38 scenes at four sizes looked at by eye, before and after the fixes.
- Crash hunts: desktop and phone random input for seeds 3–10 (on top of 1–2 in the suite), and two apps playing each other for seeds 3–6. No panics, no broken states.
- Frame times: every busy screen lays out in under 1 ms a frame (`frame_time`).
- Full suite: all pass (engine 67 + 7 QA tests, desktop 77 + 2 ignored: `frame_time` and the new `layout_audit`).

## Not tested here

- The real iPhone build, link and run (no Apple SDK here). The static library compiles; linking and signing happen in Xcode on your Mac.
- Sideways, the on-screen keyboard covers the lower half of the screen: the import box's text sits above it, its deck-name field doesn't. Typing upright or using Paste avoids it.
- The scene life cycle in `main.m` (see the table above) is written to Apple's documentation but hasn't run on a phone: if the app shows a black screen after launch, that's the first place to look (Xcode's console shows UIKit's scene messages).

## Dec 14, 2026 · First run on a real iPhone

- **Found on the phone:** the whole UI drawn about 10% too tall, the tab bar cut off at the bottom, and taps landing below what they hit. winit 0.30 on iOS reports the safe area as the window's inner size; eframe sizes its drawing surface from that, while egui lays out over the whole screen, so a surface the size of the safe area (390×763 on a 390×844 iPhone) was stretched over the screen. Upright it stretched vertically by 844/763 (card art came out 1.55 tall to 1 wide instead of 1.4); sideways it would stretch horizontally.
- **Fix:** `vendor/winit` (patched in the workspace `Cargo.toml`) gives the whole window for `inner_size` and `inner_position` on iOS. The surface, egui's layout and touches now all use the full screen, and the app keeps its content out of the Dynamic Island and home indicator with the safe-area insets, as before.
- **Checked:** the iPhone static library builds with the patch; the desktop app is unchanged (the patch is in winit's iOS code only). Not yet seen on the phone.


# Pass 10: the iPhone redesign (Dec 16, 2026)

The phone now looks and plays like a mobile card game (see DESIGN.md, "iPhone as a game"). The desktop look is unchanged; every new piece is behind the phone-only game style.

## Bugs found and fixed along the way

| Area | Bug | Fix |
|---|---|---|
| iPhone | On Play a Friend, the Paste button next to the code box registered as a dialog control, which holds back every other tap: Host a Game, Join and the whole tab bar did nothing until you left the page another way. | Paste is a dialog control only inside a dialog. Test: `phone_pages_never_block_the_tab_bar` (every section page, upright and sideways, has no dialog-only taps and has the tab bar). |
| iPhone | Sideways, the board's ☰ tap area reached above the top of the screen. | It runs down past the short bar instead. |
| iPhone | The board's Trash and Banished tabs were 24 points tall to the finger; Meta and Top decks' Update buttons 26. | 30 and 32. |

## Checked

- Screenshots, by eye: Home, its four setting pickers, the More sheet, the board (mid-game, your turn), the deck boxes, an open deck, the builder with its deck bar, Puzzles, the league hub, Theorycraft, Replays, Stats and Play a Friend, at 393×852 and 852×393; Home and the board also at 375×667 and 440×956.
- Layout audit: the board and Home's picker added to its scenes. Remaining findings are the same kinds as Pass 9 (backdrops behind sheets, half-scrolled rows, small buttons the tap slop covers), plus Play's raised medallion reaching a few points into the page above the tab bar, which is how a raised button works.
- Full suite: all pass (engine 67 and its integration tests, desktop 78 + 2 ignored). Phone crash hunt seeds 3–6, desktop seeds 3–5: no panics.
- iPhone: `librbapp.a` builds for `aarch64-apple-ios` (release) with no warnings, haptics included.

## Not tested here

- Haptics need a real iPhone (the iOS Simulator doesn't vibrate). They follow the sound effects, rate-limited to one every 0.07 s except win and loss.
- Card art: the art host is blocked here, so every screenshot shows the no-art faces. The deck boxes and battlefields use the art when it's on.

# Pass 11: XP, Hunt and Level (Dec 17, 2026)

Asked for: a full QA round on XP ("not working correctly": can't see it, Level not turning on, XP not gained, spending broken). Every XP card (43, plus the XP Tracker token) was checked against its text in a new test file, `crates/engine/tests/xp.rs` (44 tests), and the rules around them against the Unleashed rules update (XP is a resource that's gained and spent; Hunt gives its value when its unit conquers or holds; Level N is on while you have N+).

## Bugs found and fixed

| Area | Bug | Fix |
|---|---|---|
| App | XP wasn't shown anywhere, for either player, on desktop or phone. | A jade XP counter by each player's score (desktop panels, the phone's bars and HUD), shown when their cards use XP; its tip says which Levels are on. Spend-XP abilities show the cost on their button ("Buff me · 2 XP"). |
| Engine | Master Yi, Wuju Master: "[Level 11] Your units enter ready" applied at any XP (the condition on enter-ready effects was ignored). | `enters_ready` honours the filter's condition. |
| Engine | XP from Hunt and from combats won (Grim Resolve) didn't count as "gained XP this turn", so Wily Newtfish missed it. | Every gain goes through `Game::gain_xp`, which marks it and logs the total. |
| Engine | Shepherd's Heirloom equipped for free: its Equip cost, "Spend 1 XP", wasn't read. Weaponmaster attached it for free too. | Equip costs read "Spend N XP"; equipping checks and spends it, Weaponmaster too. |
| Engine | Safety Inspector asked about its 3 XP as it resolved, not as an additional cost while it's played (so a countered Inspector kept the XP); at a 3–4 player table "each player kills a unit" skipped players 3 and 4; and you couldn't choose the Inspector itself as your unit. | A real additional cost (like Conscription and Poppy, Defender of the Meek); every player still in, in turn order; any of your units. |
| AI | The AI gave XP no value (it spent it on anything) and never paid Conscription's 5 XP, so it aimed Conscription at units too big to take and wasted it. | XP is in the position value (`ai::xp_value`: a little per point, a step for each Level its known cards use, next to nothing for decks without XP cards), and spells are also tried with their optional extra cost paid. |
| Puzzles | 24 of the 678 puzzles were mined from games that relied on the bugs above (e.g. a Heirloom equipped with no XP, units entering ready under Wuju Master at 0 XP), so they no longer play out. | Removed (`puzzles -- prune`); 646 remain, all verified. |

## Checked and fine

Hunt on conquer and on hold, values adding up across units, units elsewhere not counting; Level 3/6/11/16 thresholds on and off (also after spending, and following control); every Level card (Scorchclaw, Mosstomper, Gustwalker, Gemhand Hunter, Targonian Visionary, Master Yi Tempered and Unstoppable, Concentrate, Combat Experience, Skyward Strike, Wuju Apprentice, Bandle Soldier, Honeyfruit); every gain (Herald of Spring, Demacian Diplomat, Shepherd's Heirloom, Scrutinizing Sergeant, Scryer's Bloom, Vicious Snapjaws, Mister Root, Nilah, Scuttle Crab, Stare Down, Alpha Strike, Poppy Paragon, both Kha'Zix units, Kha'Zix and Poppy legends, Gardens of Becoming, Blood Rose); every spend (Crowd Favorite, Enthralling Protector, Megatusk, Blood Rose, the legends, Kha'Zix Evolving Hunter, Insightful Investigator, Conscription, Poppy Defender, Safety Inspector, Shepherd's Heirloom).

- Full suite: all pass (engine 67, its integration tests with the new `xp.rs` at 44, desktop 81 + 2 ignored, including `phone_pages_never_block_the_tab_bar` and three live-content tests). Phone crash hunt seeds 3–5, desktop 3–4: no panics. iPhone: `librbapp.a` builds for `aarch64-apple-ios` (release) with no warnings.
- Screens: the XP counters and an XP ability's button on the desktop board and the phone board upright and sideways (`RB_SCENE=xp`).

## Not tested here

- Saved replays of games that used one of the fixed cards may stop partway, as the puzzles did: the game no longer goes the way it went.

# Live content and app updates (Dec 17, 2026)

Asked for: a way to push updates to the phone without recompiling each time. Two parts (see docs/UPDATES.md):

- **Live content**: card data, puzzles and bundled decks download in the background and are used from the next start. Tested: a set reads; a changed byte, a set for a newer app, and card data that drops a card are all refused; a check against a local web server downloads a newer set, skips one that isn't newer, and keeps the good set when the site's set is broken; the publishing tool checks a set the way the app uses it (1,110 cards, 20 meta and 58 top decks import, 646 puzzles win) and only bumps the version when a file changed. Screens: the Updates panel (phone and desktop), the More sheet's Updates row.
- **App builds**: `.github/workflows/iphone.yml` builds an unsigned .ipa on GitHub's Mac (only that job runs on macOS), releases it, and publishes a SideStore source (`tools/sidestore_source.py`, run here against a stand-in .ipa: newest first, older builds kept) and the content set. Not run here: there's no macOS or GitHub access in this workspace, so the workflow and `ios/build.sh ipa` run for the first time on GitHub. The YAML parses and the source step was run locally.

# Pass 12: feel like a game, code an engineer would sign off on (Dec 17, 2026)

Asked for: two friends (an engineer and a designer) said the app "felt very AI like" and that they could make
a 10x better simulator; close that gap. Goals picked: looks and feels like a real game, plays better, code
they'd respect.

## What changed

| Area | Before | After |
|---|---|---|
| Look | The League client: navy ground, hextech gold frames and corner filigree, Inter everywhere. | One table: a cloth mat everywhere, printed zones, battlefields painted with their own art, runes as cards, deck and trash as piles, score rings, slate instead of navy. See DESIGN.md. |
| Type | Inter and Inter Tight. | Fraunces (display, numbers), Barlow (reading), Barlow Semi Condensed (labels), an Inter Tight subset for arrows and checks. |
| Motion | Cards teleported between zones; only new units popped in. | `motion.rs`: cards travel (hand to table, deck to hand, rows close up), exhausted units turn sideways, hits shake and flash, deaths burn away, points fly to the score. |
| Sound | Synthesized tones. | Kenney CC0 card-table foley, 56 takes over 24 sounds, rotating. |
| Copy | Status sentences and labels everywhere ("3/5 runes · 4 in hand · deck 35"), em dashes in UI and log text. | Objects show the state; the Play screen's summary line, "PLAYABLE" tags and repeated deck names are gone; em dashes out of UI and log text. |
| Code | Not rustfmt-formatted (3,466 diffs), 484 clippy warnings, app.rs 4,194 lines, CI never ran tests. | `rustfmt.toml` and formatted; clippy clean on all targets with four lints off on purpose (reasons in Cargo.toml); app.rs split into app.rs, app/board.rs and app/tests.rs; `.github/workflows/ci.yml` runs fmt, clippy -D warnings and every test on each push; 11 one-off scripts removed from examples. |
| AI | Hard searched on one core. | Hard's futures run on up to four cores; the same move on any number of threads (`examples/hardtime.rs`: 30 of 30 positions, 1.6x faster on 2 cores). |

## Checked

- Full suite: engine 67 and its integration tests (2 + 3 + 1 + 11 + 7 + 38 + 50 + 44), desktop 86 + 2 ignored
  (with 3 new motion tests and 2 new sound tests). `cargo fmt --check` and
  `cargo clippy --release --workspace --all-targets -D warnings` clean.
- Screens on desktop and the phone upright and sideways, with no art and with stand-in art made locally
  (this workspace can't download the card scans): the board mid-game, sideways units, the Play screen,
  the deck library, puzzles.
- Motion checked frame by frame on an autoplayed game (exhausted units turn and their parts stay together).

## Not tested here

- Real card art under the new board (battlefield art as the zone's ground is cropped above the text box by
  `arena_uv`; tune the crop there if a scan shows its text box).
- The sounds by ear: they were chosen by analysing the files. Replace any with a file in the `sounds` folder.
- The screenshots in README below the first three still show the old look.

# Pass 13: touch on the game board (Dec 18, 2026)

Caleb: "The UI for cards activating feels clunky and touch controls feel rough with holding to view vs
playing a card." His picks: drag up to play, the card big while held, and fix the tap-then-Play-button,
target picking and ability buttons.

## Bugs found and fixed

- **Holding a card to read it played it.** On touch a press became a drag once it lasted longer than
  egui's click time (0.42 s), just after the hold reader opened (0.4 s). The drag selected the card and
  hid the reader; lifting the finger "dropped" it, which played it. The same press on your own ready unit
  started a move instead of reading it. A finger on the game board no longer goes through egui's clicks
  and drags: `touch.rs` decides per touch (tap, read, pull a card up, move units), and a read never acts.
- **A finger couldn't slide along the hand.** The touched card's hit area grew with its lift and covered
  its neighbours. With a finger each card keeps its slot; heading up, the card under the finger stays the
  one picked up, so a pull that drifts sideways doesn't swap cards on the way out.
- A card whose only legal place is a battlefield was sent to the base by Play (it defaulted to Base);
  `commit_action` uses the single legal place.

## Changed

- Pull a card up and let go on the board to play it; back in the hand to put it away; it rides above the
  finger with a pill saying what letting go does; the place under the finger lights up (desktop drags too).
- The card reader shows as soon as a finger is on a hand card.
- Ability buttons sit beside their unit, gear or legend (`ability_bubbles`) instead of in the tray.
- `RB_SCENE=board RB_FINGER=card|aim|read|ability` for screenshots of each.

## Checked

- New tests drive the real `ui()` with touch events: holding a hand card (and sliding along the hand)
  never plays or selects; a tap selects and Play plays; pulling up plays at the battlefield or base it's
  dropped on; back in the hand puts it away; a spell dropped on its target is cast, and one that misses
  waits for a tap; holding a unit reads it and dragging moves it; ability buttons sit beside the legend.
- Screenshots of the four scenes at 393×852, 852×393 and 375×667.

## Not tested here

- On a real iPhone: the thresholds (10 points for a tap, 0.35 s to read, 0.12 s on the hand) are guesses
  from common phone defaults. Tell me if taps feel missed or reads feel slow.

# Pass 14: a game, not a sim (Dec 26, 2026)

Asked for: check that everything runs correctly and efficiently, then make the simulator feel like a game:
extra animations for certain cards, a board that feels like an actual game of Riftbound. Picked: the look of
a Riot digital card game, special animations for champions, legends and big spells, desktop and phone alike.
What it looks like and why: DESIGN.md, "a Riot digital game".

## The audit

Every check, run on the new engine code (it only adds effects, which aren't part of the state hash):
- Full suite green (below). `sim 300`: 0 unfinished, 0 stuck. `qa 600 random` and `qa 200 meta`: 0 panics; the
  only flag is the known Orianna showdown at the start of a turn (pass 1, a correct ruling). `cardcheck`:
  nothing new. `offerfuzz 40`: 0 refused. `replaycheck 60`: 0 differ. `puzzles check`: 646, 0 broken.
  `partials`: 0.

## Bugs found and fixed

| Area | Bug | Fix |
|---|---|---|
| App | A conquest's point flew from the wrong battlefield. `FxKind::Conquer` carried the player, and the app read it as a battlefield index (seat 0 conquering battlefield 1 sent the point from battlefield 0). A point from a card flew from whichever battlefield you held. | The engine says where a point came from: `Conquer { pi, bf }`, `Score { pi, bf }` (`None` for a card's point). |
| App | Every screen repainted at full speed all the time, menus included (fans on a laptop, battery on a phone). | Continuous repaint only in a game, while something moves or while the pointer is down or moving; otherwise every 33 ms. |
| App | A choice that came right after a champion's play (Jinx's "discard 2") opened over its entrance. | The prompt waits for the entrance (`Cine::holds_prompt`). |
| Tests | `friends_at_an_online_table` failed about one run in eight (twice on main's CI). It knocked a friend's copy out of step while a prompt was open on it; answering re-runs the action from the snapshot taken before it, which undid the damage, so there was nothing to catch. | The test waits for a moment with no prompt open, as the 1v1 desync test does (150 runs, 0 failures; 10 of 80 failed before). |

## What changed

- The board is an arena: each battlefield's art washed wide behind its half, framed zones with gilded corners,
  a showdown lights its battlefield. Legends flare when they act.
- `vfx.rs`: one particle and light system drawn as a single mesh (18 looks, flying shots, rings, lightning,
  beams, columns, rays, flashes, screen shake, motes over the board).
- `app/cine.rs`: the engine's effects become sequences. Champions make an entrance; big spells show their card,
  then their effect travels in its own look (about 100 champion looks and the named spell signatures); damage,
  jolts and deaths wait until the effect lands; the AI waits for a sequence (never more than 3.2 s; never with
  a friend). New engine effects for it: `Activate`, `Resolve`.
- Rules panel: Effects Full / Light (Light: no entrances or big cast cards, no shake, fewer particles).

## Checked

- Full suite: engine 67 and its integration tests (2 + 3 + 1 + 11 + 7 + 38 + 50 + 44), desktop 99 + 2 ignored,
  with 3 new sequence tests (a champion's entrance hides the unit, holds the AI and the next choice, then
  lands; a spell's damage number and death wait for the missile; Light skips the entrances) and 3 vfx tests
  (every look bursts, lands and clears up; Light is lighter and never shakes; particles never pass the cap).
  fmt and clippy `-D warnings` clean.
- `frame_time` now covers the board (headless layout on this machine, no GPU): quiet 0.95 ms a frame, a rocket
  sequence 1.3 ms, a champion's entrance 3.2 ms, 1,425 particles 3.5 ms, Light at its cap 1.3 ms.
  Menu screens unchanged (0.03 to 0.9 ms).
- `layout_audit`: the board has no findings at any size; the 264 findings are on menu screens this change
  didn't touch.
- Stills of every sequence (`RB_SCENE=board RB_FX=…`) on desktop and at 393×852, 852×393 and 375×667.

## Not tested here

- Real card art (stand-in art made locally; the CDN isn't reachable here) and a real GPU.
- How the waits feel over a whole game: tell me if a sequence feels long. Light keeps games quick.
- A real iPhone's frame rate with many particles (Light caps them at 500).

# Pass 15: theorycraft, faster (Dec 26, 2026)

Asked for: make a theorycraft run about 10x faster. Picked: engine speedups that leave every game
the same, plus a smarter tuner, with the final test still all Hard games.

## Where the time went

A theorycraft run is Hard against Hard, and one Hard game took about 10 s on one core here
(`aibench`). callgrind on a stretch of Hard play: about half of it was the memory allocator (malloc
and free) and copying positions, a fifth was copying the game log into every look-ahead copy,
and `listeners()` built a fresh list for every static it checked.

## Faster games, every game the same

| Change | Hard game (one core here) |
|---|---|
| Before | 10.1 s |
| mimalloc as the allocator (app, not iOS; batch examples) + quiet look-ahead copies (no log or fx entries; the counters still count) | 3.1 s |
| `listeners()` an iterator, not a new list each call | 2.8 s |

Normal: 0.124 s → 0.041 s. `aibench 6 60` prints a fingerprint of every game (steps, turn, winner,
state hash): identical before and after each step. Theorycraft games are quiet too, and inside a pool
of game threads each game's Hard search keeps to one thread (it used to start up to 4 threads per
wave of futures on top of the pool: on a many-core PC that was dozens of threads fighting over the
cores; Hard's pick doesn't depend on it). The belief code's pool fill kept its weights instead of
working them out again for every card it picked.

## A smarter tuner

- **Normal screen.** Each round tries 6 swaps with 12 Normal games per meta deck each, on the current
  list's seeds, and plays out only the best one with Hard, if Normal doesn't call it worse.
- **Early stop.** A swap's Hard games stop once it clearly can't beat the current list by the 2-point
  bar (after a quarter of the games: the rest guessed from the current list's results in them plus the
  swap's gain so far, with two standard errors of slack). The confirmation on fresh games does the same.
- **Untouched:** the final test (every game, Hard, fresh seeds) and the rule that the tuned list is only
  kept if it tests at least as well as the starting list there.

`screencheck` (12 random swaps from the Jinx, Loose Cannon list, 12 Normal and 4 Hard games per meta
deck each): Normal and Hard results correlate at 0.33. A single swap's 80 Hard games are mostly noise
(spread about 6 points); Normal's 240 games on the same seeds are much tighter, and it called 11 of 12
random swaps from a tuned list worse. The final Hard test is what keeps the result honest.

## Before and after, same run

`theory "Jinx, Loose Cannon" --tune 300 --final 4 --threads 2` on this 2-core machine:

| | Before | After |
|---|---|---|
| Swaps looked at in 5 minutes of tuning | 1 (cut off by the clock, unfinished) | 18 (3 given Hard games, the last cut off by the clock) |
| Final test (80 Hard games) | 256 s | 76 s |
| Whole run | 556 s | 376 s |
| Final result | 46.2% | 46.2% (the same games) |

The tuning time is the one you choose, so the whole run shrinks by the final test's share; the work
done inside that time is what grew.

## Not tested here

- A many-core PC: the thread change should help more there than on this 2-core machine.
- Whether the Normal screen picks better swaps over long runs: it's only measured here as agreeing
  with Hard (0.33) on 12 swaps.

# Pass 16: momentum, the recap and the upgrade advisor (Dec 27, 2026)

Asked for: an upgrade advisor, and a momentum tracker for replays and post-game recaps. Picked: upgrades for a
chosen deck and for the whole collection, limited by number of cards; win chances with both hands known.

## Are the win chances honest?

`momcheck 120 4 24 2`: 120 Hard games between meta decks, 480 positions, each number compared with how the game
ended (Brier score: 0.25 is a coin flip, 0 is perfect).

| Estimate | Brier | A try |
|---|---|---|
| Reading the board only | 0.198 | |
| 24 tries, Normal without look-aheads, mixed with the reading | 0.143 | 1.3 ms |
| 24 tries, full Normal, mixed with the reading (shipped, with 60 tries; 30 on iPhone) | 0.122 | 14 ms |

Calibration with full Normal: positions called about 11% won 1%, 30% won 18%, 50% won 59%, 70% won 76%, 89% won
92%. That was with the reading counted as 12 tries; it ships at 6, which scored best.

## Found and fixed while building it

- The first collection search, on a real export, recommended whatever got lucky ("+13%" from 40 games). Gains
  are now pulled toward zero by their error, and games go to the cards still in the running.
- A swing on a turn change was labelled with only the point scored, which looked wrong when the odds fell: it
  now says the next draw is part of it.
- A turn change showed 68% → 10%. Split up: 28 of those points were the AI, in the tries, making a bad play before
  a turn that had really just ended; 30 were a poor draw. Tries now end the turn where the player did.
- The end screen's recap first matched its game by seed, which moves as the game plays; it matches by moves now.

## Not tested here

- Real card prices and art (both sites are blocked here), a real iPhone, and long searches (over 5 minutes).
- Whether the advisor's cards help in your hands rather than the AI's.

# Pass 17: move review (Dec 30, 2026)

Asked for: grade moves like Stockfish / chess.com. Picked: judged on what the player could know, each action,
the full label set.

`gradecheck` (8 games per AI level, 120 one-turn puzzles, 6 games judged twice):

| Check | Result |
|---|---|
| Moves of a puzzle's winning line graded Good or better | 99% of 537 |
| Ending the turn in a won puzzle instead: Inaccuracy or worse | 67% of 120 (the rest mostly still won next turn: nothing was lost) |
| Accuracy, Easy / Normal / Hard (first scale) | 94.2 / 95.9 / 97.3 |
| Winners against losers, every level | winners higher |
| Judged again in other worlds | about 80% of flagged moves flagged again; the loss differs by 0.7 points on average |

Found and fixed on the way:
- One missed attack marked down up to five later actions of the same turn: turns are judged backwards now.
- A win the look-ahead's players can't find graded as "Best" to pass up: the puzzle solver looks for one from 5 points up.
- "Great" went to obvious plays (the only sensible use of an ability): it now takes a move the plain AI wouldn't pick.
- Scores bunched in the mid nineties, and lopsided games gave both sides 100: a steeper scale, weighted to when the
  game was open.

Known limits: the players in the look-ahead are the Normal AI, so a plan it wouldn't follow up (long hidden-card
lines most of all) can be marked down unless you followed it up that same turn. About one flagged move in five is
borderline.

# Pass 18: overnight training (Dec 30, 2026)

The numbers are in docs/AI.md. Tests: a run practises, takes exams, stops, and a second one carries on from it; a new best
is only ever kept with its file on disk; a cut or foreign network file is refused; the Train page starts, stops and
starts over (asking first). Rejected here for real: a version that won 51.0% of 1,600 exam games.

Not tested: a whole night, and Windows (this workspace has two Linux cores).
