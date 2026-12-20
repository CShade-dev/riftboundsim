# CLAUDE.md — Riftbound Practice Sim (Rust)

## What this is
A native desktop simulator for the Riftbound TCG (Riot's League of Legends card game), used for personal practice against a basic AI. It's written in Rust: an engine crate plus an egui/eframe desktop app with a fully hand-drawn UI. The goal is Hearthstone-level frictionlessness: the engine enforces every rule, so the player only sees legal options and never does bookkeeping. The UI should feel polished: glows, animation, drag-and-drop and a clear hierarchy.

The owner (Caleb) knows Riftbound well. Treat his rules knowledge as authoritative alongside the Core Rules. When a rule is ambiguous, ask him rather than guess.

## Working agreement
- Before you start a task, think the change through end to end and ask your clarifying questions first. If you have none, say so, then go ahead.
- Rules accuracy comes first, and smoothness second. Never trade correctness for convenience silently. Add a setting or a smart default instead.
- Combat damage assignment is ALWAYS the human player's choice, never auto-assigned. "Kill the most" is fine as an explicit button.
- UI quality matters ("make the UI super nice"). Check visual changes with screenshots (see below), not just a compile.
- Any text meant for outside this repo (posts, store pages, emails) must go through Caleb's anti-AI writing pass before he uses it.

## Commands
```bash
cargo run --release                                   # play
cargo test --release                                  # engine rule tests + UI interaction tests (must stay green)
cargo fmt --all && cargo clippy --release --workspace --all-targets -- -D warnings   # CI fails on either (rustfmt.toml; lint policy in Cargo.toml)
cargo run --release --example sim -- 500     # AI-vs-AI soak; exits non-zero if any game stalls
RB_AUTOPLAY=1 cargo run --release                     # the AI plays both sides (for watching or screenshots)
RB_SCENE=assign cargo run --release                   # jump straight to a damage-assignment prompt
RB_SCENE=decks cargo run --release                    # open the deck library
RB_WINDOW=393x852 RB_TOUCH=1 RB_SAFE=59,0,34,0 cargo run --release   # the iPhone layouts, upright (852x393 + RB_SAFE=0,59,21,59: sideways)
./ios/build.sh                                        # on a Mac: build the iPhone app and open it in Xcode
RB_SCENE=puzzles RB_TODAY=2026-12-16 cargo run --release   # the Puzzles page on a given day (RB_SCENE=puzzle: play it)
cargo run --release -p rb_engine --example puzzles -- check   # every bundled puzzle still wins (mine / build: see Puzzles below)
cargo test --release -p riftbound --lib -- --ignored layout_audit --nocapture   # every screen at every size: overlapping, tiny or off-screen buttons
RB_IMPORT_FILE=deck.txt cargo run --release           # open the import dialog pre-filled (screenshots)
RB_DECKS_FILE=/tmp/decks.json cargo run --release     # use a different saved-decks file
RB_ART_DIR=/tmp/art cargo run --release               # use a different card-art cache folder
RB_NO_ART=1 cargo run --release                       # start with card art off
cargo run --example coverage [-- --list OGN]          # scripting progress per set / unscripted cards in a set
cargo run --release --example deckinfo -- decks/x.txt # check a deck file: legality + every unscripted card with its text
cargo run --release --example train -- bench 100      # AI levels vs Normal (see docs/AI.md)
cargo run --release --example metacheck [-- file...]  # meta decks (or given lists): legal, no bans, unscripted count
cargo run --release --example metaplan [-- --cards]   # scripting queue that unlocks the 20 meta decks fastest
RB_META_FILE=/tmp/m.json cargo run --release          # use a different meta-cycle file ({"on":true,...} to preview the panel)
python3 -I tools/build_cards.py cards.json            # rebuild the card snapshot (see "Card data")
cargo run --release --example theory -- "Jinx, Loose Cannon" "Falling Star:3" --tune 300 --final 20   # theorycraft run without the UI (Hard; --level normal for a quick one; --list deck.txt starts from that list; --tune-games n)
cargo run --release --example theory -- "Teemo, Swift Scout" --list decks/x.txt --tune 300 --tune-games 6 --final 50 --threads 2 --out decks/y.txt   # start from your list (unlocked)
cargo run --release --example compare -- --games 100 --seed 9 a.txt b.txt   # lists vs the 20 meta decks on the same fresh games
cargo run --release --example pilot -- deck.txt 30 176 48      # one deck vs the meta under two AI flag sets (AI changes)
cargo run --release --example cardlist -- Mind,Chaos "[Hidden]"   # scripted, legal cards in some domains (text filter optional)
cargo run --release --example sidesearch -- deck.txt --opps "LeBlanc,Sett" --lock "Card" --secs 240 --k 5 --out d.txt   # build a sideboard for the worst matchups, with an in/out guide
RB_SCENE=theory|theory_legends|theory_start|theory_from|theory_run|theory_results cargo run --release   # theorycraft screen states for screenshots (theory_start: the Start from tab; theory_from: results of a quick run from the Jinx top deck; RB_THEORY_TUNE=k picks a tuning time)
RB_SCENE=setup|setup_bo3|sideboard cargo run --release      # battlefield pick (single / Bo3 game 2) and the sideboard screen
RB_SCENE=league_new|league_packs|league_build|league_hub|league_prize|league_setup|league_over|league_game|league_pack_drag|league_pack_open|league_pack_epic|league_pack_done cargo run --release   # Sealed League screens (nothing saved; league_game: a game with no Legend or champion; league_pack_*: the pack opening mid-tear, before the Epic, on it, done)
RB_SCENE=replays|replay|replay_pile|replay_log RB_AT=60 RB_REVEAL=1 cargo run --release   # replay list / viewer at a move (RB_REPLAYS_DIR for test files)
REPLAY_OUT=/tmp/rp cargo run --release --example replaycheck -- 60 1   # record games, reload, rebuild: every end must match (also writes them)
cargo run --release --example theoryqa -- --cores 40 --runs   # theorycraft: build-check every legend × random cores, then a short run each
cargo run --release --example qa -- 600 1 random      # invariant sweep (also: meta); QA_GAME=n QA_LOG=40 to dig into one game
cargo run --release --example cardcheck               # play every card, ability, legend and battlefield once
cargo run --release --example offerfuzz -- 40 1       # anything offered as playable that dispatch then refuses
python3 tools/text_spec.py > /tmp/s.json && cargo run --release --example textcheck -- /tmp/s.json   # simple card text vs measured effect
```
cargo run --release --example replayverify -- <dir>   # rebuild every replay in a folder; both seats' copies of a friend game must end alike
QA_DIFF=1 cargo run --release --example qa -- 3000 1 random   # also print which cards appeared or vanished when the card count changes
QA_IMPORT_N=200000 cargo test --release -p rb_engine --test import_fuzz   # mangled deck lists never panic or blow up
QA history and what's still untested: `docs/QA.md`.
RB_SCENE=mp cargo run --release                       # the Play a friend screen
RB_MP_LOCAL=1 RB_MP_HOST=1 RB_MP_CODE_FILE=/tmp/code.txt USERNAME=Host target/release/riftbound   # host on start, code to a file (LOCAL: no relays, same machine)
RB_MP_LOCAL=1 RB_MP_JOIN="$(cat /tmp/code.txt)" USERNAME=Friend target/release/riftbound           # join on start
#   add RB_MP_AUTO=lobby|setup|game (ready up that far), RB_AUTOPLAY=1 (the AI makes your moves), RB_MP_BO3=1 (host: Best of 3),
#   RB_MP_SAY="gl hf" (chat on connect), RB_MP_CHAT_OPEN=1, RB_MP_CONCEDE=8 (concede at move 8). Run each app on its own Xvfb display.
RB_WINDOW=1120x740 target/release/riftbound           # open at another window size (1120x740 is the smallest allowed)
RB_SCENE=table|table_duo|table_ffa3|table_ffa4|table_2v2 RB_AT=150 target/release/riftbound   # free-for-all / 2v2: the setup screen, or a game RB_AT AI moves in (stops at your main phase)
QA_MULTI_SEEDS=80 cargo test --release -p rb_engine --test multi ai_games   # many AI games in each multiplayer mode, checking the two-player combat limit and shared points
RB_NO_SOUND=1 target/release/riftbound                # no audio device (screenshots); RB_SOUND_FILE / RB_SOUNDS_DIR: other settings file / sound folder
RB_SCENE=prompt_unit|prompt_yes|prompt_mode|prompt_loc|prompt_discard|prompt_mulligan|pick|neeko|assign target/release/riftbound   # each kind of choice pop-up
RB_SCENE=board RB_INSPECT="Teemo, Strategist" target/release/riftbound   # a quiet board with a card in the side panel's reader
RB_HOVER=640,746 target/release/riftbound             # pretend the pointer rests there: hover states and tips in screenshots (no xdotool here)
cargo run --release --example champwatch -- 300 [deck.txt]   # follow every Chosen Champion through AI games; prints each time one leaves the trash (should all be card effects)
cargo run --release --example gfwatch -- 12           # goldfish every bundled list; prints any play the goldfish made that a card of yours didn't force
cargo run --release --example flagdiff -- 51376 51888  # how often two Normal flag sets would pick differently (before spending an hour benchmarking)
cargo run --release --example coach -- hardvs 160      # the new Hard vs the previous release's Hard, head to head (~15 min here)
RB_MP_KEY=abc target/release/riftbound                # this app's network key (online tables tell friends apart by it; two apps on one machine need different keys)
RB_DECK="Kai'Sa" target/release/riftbound             # open the deck library on a deck (index or part of its name); RB_SPEED=1 starts its speed test
RB_SCENE=goldfish RB_DECK=3 [RB_SECOND=1] [RB_SCENE_OVER=1] target/release/riftbound   # a goldfish game (RB_SCENE_OVER: the AI plays it to the end screen)
RB_COLL_TEXT=/tmp/export.txt [RB_COLL_SAVE=1] target/release/riftbound   # the collection box with that export pasted in (SAVE: saved)
RB_SCENE=meta_update target/release/riftbound         # the meta update preview, built from made-up lists (the deck sites aren't reachable from tests)
RB_SCENE=top_update target/release/riftbound          # the top decks re-pull preview with a few made-up changes; RB_SCENE=top_demo: as if the articles were read
RB_DECK="Top: Kai'Sa" RB_LIB_SCROLL=1800 target/release/riftbound   # a top deck selected, the library list scrolled to the Top decks group
cargo run --release --example top_build -- cands.json > decks/top/manifest.json   # rebuild the bundled top decks from candidate lists (first legal per legend wins)
cargo run --release --example qa_batch -- lists/*.txt   # one line per list: legend, sizes, problems, rule errors, banned cards
RB_SCENE=builder RB_WEB_DEMO=1 target/release/riftbound   # the builder with a sample source-test result (riftdecks refusing)
cargo run --release --example qa_pacode -- <code>      # what a deck code (Piltover Archive format) decodes to
RB_SCENE=theory_owned target/release/riftbound        # theorycraft with "Only cards I own" on (needs a collection)
RB_SPEED_FILE / RB_COLLECTION_FILE / RB_META_UPDATE_FILE / RB_TOP_UPDATE_FILE / RB_STATS_FILE=/tmp/x.json   # use other files for speed results, the collection, the meta update, results
cargo run --release --example goldfish -- 1000 "Kai'Sa" [0|1|2]   # speed test meta/starter decks (name filter, AI level)
cargo run --release --example collsample > /tmp/export.txt       # a made-up collection export in a few list shapes
cargo run --release --example collread -- export.txt [deck.txt ...]   # how an export reads (unknown lines, name/code mismatches) and what each meta deck misses
cargo run --release --example collbest -- export.txt --sim 20 --out dir   # best deck a collection builds: every meta/top list's shortfall, an owned build per legend, those vs the meta (--level hard, --only "a,b", --baseline, --decks a.txt,b.txt, --detail)
# theory and sidesearch take --owned export.txt to stay inside a collection
cargo run --release --example sealedpeek -- [seed] [packs]   # a random Sealed pool and the AI's build from it
GF_SHOW=1 cargo run --release --example goldfish -- 1000 "LeBlanc"   # also list games that stalled or weren't won, by index
cargo run --release --example qa_gf_one -- leblanc 4 1000           # how goldfish games won by turn 4 scored their points
QA_META_N=1000 cargo test --release -p rb_engine --test meta_fuzz   # meta proposals from random lists are always installable
cargo test --release -p riftbound -- --ignored frame_time --nocapture   # ms per frame on the busy screens
Screenshots on Linux without a display: `Xvfb :99 -screen 0 1480x920x24 &`, then `DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1 RB_AUTOPLAY=1 target/release/riftbound &`, then `import -window root shot.png`.

## Source of truth for rules
- Core Rules PDF (updated Oct 9, 2026), linked from the Rules Hub: https://playriftbound.com/en-us/rules-hub/
- Errata for every set are linked from the Rules Hub. Of our cards, only Targon's Peak has errata.
- Card text comes from the bundled snapshot (see "Card data"), which already has the errata applied.
- `docs/RULES_AUDIT.md` lists every rule we implement or deliberately simplify, with CR numbers. Keep it current.
- Comment engine code with the CR rule number it implements (e.g. `// 467.2.c`).

## Engine architecture (crates/engine)
- `Game::ask_src` is the card whose play, ability, spell or trigger is being worked out (kept while its prompt waits, restored when a nested one finishes, cleared when a play or ability is done and at each `dispatch`). The app shows it beside the prompt. It isn't part of the state hash.
- `Game::trash_taken`: `h::take_from_trash` notes the card so `h::play_free` logs "plays X from the trash (ignoring its cost)". Without it a champion revived by Glasc Mixologist looked like it came back by itself.
- **`Game` is plain data and `Clone`.** Players act through `Game::dispatch(player, Action)`, which returns `Err(msg)` if the action is illegal and leaves the state unchanged. Choices are answered with `Game::answer(player, Ans)`.
- **Choices use replay, because stable Rust has no generators.**
  - Engine code is straight-line and calls `self.ask(Req)?`.
  - If the answer isn't known yet, the action returns `Stop::Need(req)`. The game then stores a `Pending` with the snapshot from before the action, the action itself, and the answers so far.
  - `answer()` re-runs the action from that snapshot with one more answer. The RNG lives in the state, so replays are deterministic.
  - Log entries and fx (`fx_n`, `log_n`) have sequence numbers, so the UI never shows a replayed effect twice.
  - `auto_answer()` skips prompts that have exactly one legal answer, except `Assign`, which always asks.
- **Prompt kinds (`Req`):** `Discard`, `YesNo`, `PickUnit`, `PickCard`, `PickLoc`, `Assign`. `sanitize()` falls back to a legal answer, and `ai::ai_choose()` answers any of them.
- **Chain and priority (CR 327-340):**
  - Spells and activated abilities go on `chain`; units and gear resolve immediately (337.2).
  - The controller of the newest item gets priority (337.4). Two passes in a row resolve the newest item.
  - `chain_starter` tracks whether a chain began with a trigger, because Focus doesn't pass after a trigger chain (346).
- **Triggers (383):**
  - Triggers are data (`Trig` enum) queued with `trig()`. `flush_triggers()` puts them on the chain during cleanup, Turn Player's first (the attacker's first during a combat, 466.2.d.1), and `resolve_trigger()` runs them.
  - Never resolve a trigger inline.
- **Cleanup and flow:**
  - `state_cleanup()` handles the win check, lethal kills, control loss (Open state only), hidden cards on battlefields their owner doesn't control, removing Contested status, and flushing triggers.
  - `settle()` runs after every change. It hands out priority, starts staged showdowns or combats (`begin_staged`, only in a Neutral Open state), and resumes the turn steps (`run_steps`).
- **Showdowns and combat:**
  - Moving onto a battlefield you don't control sets `contested`. Once the chain is empty a showdown starts, or a combat showdown if enemies are there, and the contester has Focus.
  - When all players pass in a row it ends. Combat then asks the attacker, then the defender, to assign damage (467.2.c).
  - Combat cleanup heals all units and recalls attackers if defenders remain.
- **AI entry points:** `ai::ai_act_with(g, seat, &Policy)`, `ai::ai_choose`, `ai::ai_step_with`, `ai::play_out`. `ai::determinized(g, viewer, seed)` builds a copy with the opponents' hidden cards replaced by a fair guess (`belief.rs`).
- **Ability numbers:** `Action::Ability { payer, src, idx }` names an ability by its card's script index; `AB_EQUIP`/`AB_EMPOWER` (900/901) and `AB_GRANTED + i` (1000+) for one another card gave the object (Dominus's "Ready me"), so it can't be mistaken for the object's own ability `i`. Inputs saved before that (a given ability by its plain `i`) still resolve when the object has no own ability `i`.
- **"Move/kill any number" loops** (Emperor's Divide, Corrupted Dragon, Azir, Bard, Tricksy Tentacles, Decree of Discord, Fox-Fire, Hexplosive Minefield) offer each unit once: a unit the effect can't move (Minotaur Reckoner, Determined Sentry, Vilemaw's Lair) or kill would otherwise be offered forever. Write new ones the same way.
- **XP (Unleashed):** `Player::xp`. Gain only through `Game::gain_xp(pi, n, why)` (Hunt, `Eff::Xp`, a combat won via `win_xp`): it sets `xp_gained` ("gained XP this turn", Wily Newtfish) and logs the total. Spend only through `Game::spend_xp` (false, nothing spent, when short): ability costs (`cost().xp(n)`, checked in `ability_info`), Equip costs written "Spend N XP" (`parse_cost` reads them; Weaponmaster pays them too), optional additional costs as `ExtraCost` (Conscription, Poppy, Defender of the Meek, Safety Inspector: paid as the card is played, `ctx.paid` after). Level N is `Cond::Level(n)` (the source's controller's XP, so it follows control) or a closure on `xp`; conditions on `Stat::EnterReady` filters are honoured (`enters_ready`). `AbInfo::xp` is the XP an ability spends (the buttons show it). The AI values XP in `evaluate_p` through `ai::xp_value` (0.5 a point, +2 per Level its known cards use that's reached, next to nothing for decks without XP cards) and tries spells with their optional extra cost paid (`with_extra`); `ai::uses_xp(g, pi, own)` says whether to show a player's counter. `tests/xp.rs` checks every XP card.
- **Live content (`content.rs`):** `content::set(Overrides)` before anything reads the data replaces the bundled `cards.json`, puzzles, meta and top manifests (each read once; a part that doesn't parse falls back to bundled). `content::check` is the quick validation (reads; keeps every bundled card by name and key; puzzles unpack). `meta::bundled`/`top::bundled` drop decks that don't import rather than panic. `examples/content.rs` publishes a set (deep checks with the set in use: decks import, every puzzle wins; version bumps only on change). The app side is `crates/desktop/src/content.rs`.
- **Read-only helpers for UI and AI:** `play_info`, `hide_info`, `abilities_of`, `ability_info`, `can_move_to`, `movable_units`, `might`/`might_with` (role-based Assault/Shield and battlefield modifiers), `pay_plan`/`base_cost` (auto rune payment: exhaust for Energy, recycle for Power, and the same rune can do both).

## Card data and decks
- **`data/cards.json`** is a snapshot of every card (1103 cards, 1407 printings, all six sets including Radiance), bundled into the binary. It comes from the `cards.json` release asset of https://github.com/LouisCourrian/riftbound-cards (a scrape of the official Card Gallery with errata merged in). `tools/build_cards.py` turns it into one record per card (CR 132.4) with every printing's code. It also fixes the gallery's legend names ("Daughter of the Void" becomes "Kai'Sa, Daughter of the Void") and one wrong tag (OGN Karma). To refresh it, download a newer release asset and re-run the script. The user chose a bundled snapshot only, so there's no live fetching.
- **`catalog.rs`** loads the snapshot and looks cards up by printing code (`OGN-030`, `OGN-030a`, `OGN-302*`, `VEN-R01`, `VEN-SP1`) or by name (`Jinx, Demolitionist` / `Jinx - Demolitionist`). A catalog card is scripted when a `CardDef.name` equals its `full` name exactly.
- **Text symbols** in `text`: `[S]` Might, `[A]` a rune of any domain, `[C]` a rune of the card's own domain(s), `[T]`/`[E]` exhaust, `[2]` 2 Energy, `[R]/[G]/[B]/[O]/[P]/[Y]` Fury/Calm/Mind/Body/Chaos/Order, `[>]` a separator. `catalog::pretty` spells them out for display.
- **`deckcode.rs`** is a port of `@piltoverarchive/riftbound-deck-codes` 1.5.0 (versions 1-6). The README example code is a test vector. The code's main-deck array holds everything (legend, champion copies, battlefields, runes) and the Chosen Champion is a separate trailer.
- **`decks.rs`** imports the three formats (deck code, text list, TTS list; Pixelborn strings too), exports them, and validates against CR 103. `Deck::playable()` turns a legal, fully scripted deck into the engine's `DeckList`, and `Game::with_decks` starts a game with any two.
- **Radiance domain fix:** the gallery scrape has 30 RAD cards (RAD-001..138) with a wrong or empty domain. `build_cards.py` sets their domain from the card number (blocks of 23: Fury, Calm, Mind, Body, Chaos, Order). SFD/UNL rune printings (`SFD-R05a`) aren't in the gallery; `catalog::by_code` maps R01..R06 to the basic runes.
- **`bans.rs`** is the dated Standard ban list. `Deck::validate` reports banned cards as warnings (precons with banned cards stay playable); `Deck::banned()` lists them for strict checks.
- **`meta.rs`** + `decks/meta/manifest.json`: the 20 meta-cycle lists (one per top-20 legend, with author, source URL, and event vs community) and `meta::Cycle`, the shuffle bag (each deck once per round, no back-to-back repeats). The desktop app adds them to the library as META decks and keeps the bag in `meta_cycle.json`. The cycle stays locked until all 20 are playable (user's choice: "wait until all 20 work"). See `docs/META.md`.
- **Shell (`app/shell.rs`):** menu screens draw under the section bar (`NAV_H` 52) into the `page` rect, not the full window; `App::tab()` says which section a screen belongs to (None = whole window: game, replay, match setup/sideboard, a connected friend's lobby or online table). `ui()` handles `Btn::Nav(k)` and the bar's sound buttons before any screen's input, and `nav_to` closes the screen you leave the way its Back would (`league_keep_deck` in the league builder). Every page header is `page_head` (title on the content's left edge, optional crumb button = that screen's old Back, sub-line; 64 px, 52 under 860 px); empty pages use `empty_state`; in-page tabs use `page_tabs`. Margins: `MARGIN` 24, `GUTTER` 16. Button styles: `accent` (one per screen), `slate`, `ghost`, `option`/`selected` for option sets, `red`; `btn_case` turns capitals into Title Case (write new labels in Title Case). `frame()` (corner trim) only on hero panels. Design rationale: docs/DESIGN.md, "The client shell".
- **Desktop:** `library.rs` stores imported decks as deck codes in `decks.json` in the user's data folder. `app/decks_ui.rs` has the menu (a deck slot for you and one for the AI) and the deck library (list, card grid with "NOT SCRIPTED" marks, preview, import dialog, copy as code/text/TTS).

## Card art
- `art.rs` fetches the official scans from Riot's card CDN (the `images` URLs in the snapshot, one per printing). It caches them in `<data dir>/riftbound-sim/art/<CODE>.img` and uploads them as textures. It asks the CDN for a 640px JPEG (`?w=640&fm=jpg&q=85`) and falls back to the original PNG.
- Drawing never waits: `art::get(code)` returns a texture or queues the image, and the caller draws the hand-made face meanwhile. Images that fail aren't retried until "Download all art" is pressed. Offline play works from the cache.
- Full scans are used for cards (hand, preview, deck grid, menu, spotlight); battlefield scans are landscape and get turned sideways. Small board pieces (units, gear, battlefield backdrops) use an artwork crop: `draw::art_uv`, with the tunable `ART_CX/ART_CY/ART_H` constants.
- The printing shown is the deck's own (alt arts stay alt arts): `art::set_printings` at game start, `cat_face_code` in the deck screens.
- The deck library has "ART: ON/OFF" and "DOWNLOAD ALL ART" (about 1,400 images).
- This workspace can't reach the CDN, so layout was checked with generated test-pattern images in `RB_ART_DIR`. If crops look off with real art, adjust the constants.
- Respect Riot's policy: the art is Riot's. It's fetched from their CDN for this personal tool and isn't bundled or redistributed.

## Scripting every card
Every card has a script (`scripts/meta1`–`meta6`, one or more modules per set, then `fix1`–`fix2` for the cards that were partial). None are partial now; `cargo run --release --example partials` should print 0. If part of a card's text can't be done yet, mark it `.partial("what's missing")` and add it to `docs/RULINGS.md`. Don't leave a card silently half-done. Where the rules are unclear, pick the Core Rules reading, log it in `docs/RULINGS.md`, and carry on.

## Adding a card
1. Read the card's `text` in `data/cards.json` (post-errata) and check its set's errata page.
2. Add `r.add("Full Name", sc()...)` in `crates/engine/src/scripts/` (one module per batch, registered in `scripts/mod.rs`). `docs/SCRIPTING.md` documents the DSL. Stats and printed keywords come from the snapshot, so a keyword-only card is just `sc()`. Use `custom(fn)` for one-off logic; helpers are in `scripts/h.rs`.
3. Give spells an `.ai(AiKind)` hint.
4. Things to get right:
   - Choices made while playing from facedown are restricted to that battlefield (811).
   - Units and tokens with no stated location let the player choose: base or a battlefield they control (355.2.a, `pick_loc`).
   - Abilities without Action/Reaction can only be used in your own main phase, Open state (381).
   - "-N Might" is `might(o, -N)`. `minus` is only for "to a minimum of 1".
   - Card choices go through `ask_card` (pass the cards being looked at as `extra`).
5. When a batch needs a new engine hook (an event, a static, a player flag), add a rules test for it.
6. Run `cargo test --release`, `--example fuzz -- 400 <seed>`, `--example metasim -- 2` and `--example sim -- 300`. Then update `docs/SCRIPTING.md` (`--example coverage`) and `docs/RULINGS.md`.

## Desktop app (crates/desktop)
- **Files:** `app.rs` is the App's state, input, AI pacing and effects; `app/board.rs` draws the desktop game screen and the pieces both forms share (unit rows, `rune_row`, `jolt`, XP badges, `background`); `app/tests.rs` holds the app-level tests (`include_str!` paths there are three levels up). Keep new screens in their own `app/*_ui.rs`.
- **Design rules:** read `docs/DESIGN.md` before UI work. Tokens are in `draw.rs`. Orange (`accent()`) is only for the next action; chosen options use `selected()`; no digits in a font that lacks them (`display()`/`title()`), use `figure()`; re-run `tools/contrast.py` after changing a colour.
- **Immediate mode.** Every frame draws the whole scene with `draw.rs` primitives and records hit rects (`Frame.hits`). Clicks and drops hit-test the topmost rect.
  - A modal pushes a marker so only modal hits count.
  - Hover uses last frame's hits.
- **Interaction state** lives in `Sel`: `Card` (with `Mode`: Discard / Sac / Tg / Loc / HideBf / Ready), `Units`, `Ability` and `Inspect`.
  - `advance()` walks a card through its required choices, then `commit_action()` plays it.
  - `on_hit()` handles clicks and drops the same way, and the UI tests in `app.rs` exercise it.
- **Pacing:** `tick()` drives the AI with small delays and auto-passes for the human.
  - It passes automatically when you have no legal response. `skip_stop()` also skips your own chain items, triggers, and the first focus of a non-combat showdown you started.
  - "Full control" in the Rules panel turns that off.
- **Effects** come from engine `fx`:
  - Units pop in.
  - Damage numbers float up and dead units fade out.
  - Cards the opponent plays get a spotlight.
  - Turn changes show a banner and points pulse when scored.
- **Choices (`app/prompt_ui.rs`).** Every engine prompt is one pop-up: the asking card in a reader column on the left (it switches to the option you point at), the options as real card faces (`opt_grid`, as large as fits), buttons bottom-right. Units carry their place under the card and their current Might (and damage) on it; battlefields and your base are cards too; a Mode whose options all name cards (Neeko, Fallen Feline) shows those cards. The asking card is `prompt_src`: the yes/no's own card, else `Game::ask_src` (set by the engine while it works out a play, ability, spell or trigger), else a card named before the prompt's colon. `split_prompt` turns "Lightning Rush: choose a card" into the title and one instruction line.
- **Card reader (`draw::card_reader`, `card_reader_cat`).** A card laid out to read: art banner, cost and Might gems, name, type and tags, then the rules text at reading size (`rules_job`: keywords bold gold, costs spelled out in their colours, reminder text quiet and italic, shrinking only as far as it must to fit). `Live` adds what a unit or gear is doing now (`live_of`: current Might against printed, damage, exhausted/stunned/buff/temporary, granted keywords, attached gear). Used by the game's and the replay's side panel, the pop-ups, the deck library, the builder, the sideboard screen and the trash/banished piles.
- **Less text, hover help.** Helper sentences moved into tips: `Frame::tip(rect, text)`; the last tip under a pointer that has rested 0.35 s draws (`draw_tip`). Under a pop-up only its own buttons may show one. New screens: keep labels short and put explanations in tips.
- **Fonts:** Fraunces SoftHeavy (`display()`/`title()`/numbers), Barlow Medium/Bold (`body()`/`bold()`), Barlow Semi Condensed Bold (`ui_font()`/`label()`), all OFL; `Symbols-InterTight.ttf` (3 KB subset: arrows, ✓ ✗ ★) is the first fallback. Nothing has ⚔ or emoji: draw icons as vector shapes (`draw::emblem`) and pass log text through `clean()`.
- **Look ("at the table", Dec 17, 2026):** see docs/DESIGN.md. `mat()` (cloth texture made once, `TextureWrapMode::Repeat`) is the ground of the board and, darkened, of every menu (`background()`); `printed_zone()`, `pile()`, `rune_card()`, `arena_uv()` (battlefield art as the zone ground). Slate, not navy: don't reintroduce blue-heavy fills (b - r ≥ 10 under 95). Game-style buttons on desktop too (`set_game_style(true, …)`).
- **Motion (`motion.rs`):** call `motion::frame(now, size)` once a frame (frame_ui does). Draw cards/units at `motion::place(uid, target)` / `place_from(uid, target, spawn)` and angle `motion::tilt(uid, a)`; hit-test the target rect, never the drawn one. Anchors (`motion::anchor(spot(KIND, pi), rect)`) mark decks, scores and battlefields for flights. Exhausted units are turned 90° in a slot `uh` wide. Parts of a rotated token are positioned with `pp()` about the token centre (a sub-rect's own centre goes through `pp` first).

## Puzzles (`rb_engine::puzzle`, `examples/puzzles.rs`, `app/puzzle_ui.rs`)
- **A puzzle** is a `Replay` cut at the position (decks, seed, inputs), the side to play (`me`), turns (1: win this turn; 2: by the end of your next), the opponent mode (`Opp::Passive`: no cards, passes; `Opp::Best`: every reply; `Opp::Ai`: the Normal AI), the solution (both sides' inputs), depth, level and rating. `Puzzle::position()` replays the cut and applies the setup (Passive: the opponent's hand and facedown cards go to the bottom of its deck). `check()` replays the solution.
- **Solver:** `choices(g, pi)` is every legal input (moves of each group of up to 4 units, each play with each target set / location / sacrifice / accelerate / extra cost, abilities, hides, every answer to a prompt, damage orders). `Solver` is an AND-OR DFS with iterative deepening on your decisions (passes and answers are free), a fail table keyed by `fingerprint()` (a merge can only hide a win), a node budget, `MAX_PLY`, and an optional time limit (`limited(secs)`; the miner gives each search 10–60 s so one hard position can't stall a run). In Best mode every opponent reply must lose; the kept line has it reply as the Normal AI would (`natural`). `best_reply()` is the in-app defender: a reply that leaves you no forced win, if it finds one within about 2 s, else Normal's.
- **Bundle:** `data/puzzles.json.z` (deflated JSON, `pack()`), with `week`: each weekday's puzzle ids. `daily(day)` = that weekday's list at `(day / 7) % len`; day 0 is Monday 7 Dec 2026 (`day_of`, `date_of`, Hinnant's algorithms). `WEEK` is the schedule.
- **Mining:** `cargo run --release --example puzzles -- mine <from> <to> <out.jsonl>` (Normal-vs-Normal games between meta and top decks; one-turn puzzles at turn starts with 6+ points; two-turn puzzles from the turn before a game's winning one, using the line the winner played; robustness: three reshuffled worlds; `first_moves` counts how many first moves still win). Then `build <files...>` rates, filters (most first moves winning = dropped), assigns levels and weekdays, and writes the bundle; `check` replays every bundled puzzle; `show <id>` / `day <n>` for a look. The candidates behind the current bundle are in `tools/puzzles/` (seeds 117–1499 and 1528–2729); to add more, mine from seed 3000 up and build with those files plus the new ones. A rebuild renumbers the puzzles and reshuffles the weekday lists, so past days on the calendar get different puzzles (results stay by day). Run the solver on a thread with a big stack (the example does).
- **App:** `PuzzleRun` (the puzzle on the board: start position, deadline, tries, `Run` state, the defender's worker), `PuzzlesPage` (log, calendar month, picked day, Endless level and score). `puzzle_tick` drives it (result check, opponent by mode, Show Solution playback). A puzzle seats you at `p.me`, records no replay or stats, and ends as soon as the screen isn't Game. Today is local time (chrono; `RB_TODAY=YYYY-MM-DD` pretends).
- **Scenes:** `RB_SCENE=puzzles` (the page), `RB_SCENE=puzzle` (today's), `RB_PZ=<id>` (one puzzle, as Endless), `RB_PZ_END=win|lose` (solved or given up), `RB_PH_DRAWER=1` (the phone's drawer open), `RB_PH_SHEET=1..4` (a Home settings picker open), `RB_PH_MORE=1` (the More sheet open), `RB_SCENE=board` (a mid-game board, your turn), `RB_TAB=friends|theory|replays|…` (open a section as its tab does).

## iPhone (`platform.rs`, `app/phone*.rs`, `ios/`)
- **Build:** the crate is a library (`rbapp`, `src/lib.rs`) plus the desktop binary. `ios/build.sh` (on a Mac) builds it as a static library for `aarch64-apple-ios`, makes the Xcode project from `ios/project.yml` with XcodeGen and opens it; `ios/Riftbound/main.m` calls `riftbound_main`. eframe on iOS uses wgpu (Metal); the desktop keeps glow.
- **Can't build iOS here** (no Apple SDK). Type-check instead: a rust-src checkout at the toolchain's `lib/rustlib/src/rust/library`, stub headers in `/tmp/iossdk/usr/include`, then
  `RUSTC_BOOTSTRAP=1 SDKROOT=/tmp/iossdk IPHONEOS_DEPLOYMENT_TARGET=16.0 CC_aarch64_apple_ios=clang CFLAGS_aarch64_apple_ios="-isysroot /tmp/iossdk" cargo check -Z build-std=std,panic_abort --target aarch64-apple-ios -p riftbound --lib --target-dir /tmp/iostarget`.
- **`platform.rs`** holds what differs: data in Documents (Files app), art cache in Library/Caches, UIPasteboard copy/paste (egui has no clipboard on iOS), keeping the screen on during long runs. `PHONE` is true on iOS.
- **Forms (`phone.rs`):** `form_of(view)` is Desktop at 1000×640 and up, else Tall (upright) or Wide (sideways). Every screen's `draw_*` starts with `if self.form.phone() { return self.draw_*_phone(...) }`. Phone screens draw the same `Btn`s as the desktop, so input code is shared.
- **Phone building blocks:** `ph_head` (back chevron, title, `ph_action` buttons), `ph_scroll` (a page that scrolls by finger: content drawn from a y, hits clipped, page recorded for `phone_scroll`), `ph_footer` (the pinned next action), `ph_options`, `ph_button(_row)`, `ph_dialog` + `ph_paste` (paste-in dialogs), `PhSub(k)` tabs in `ph.sub`.
- **Game style (both forms since Dec 17):** `draw::set_game_style(true, press)` runs each frame before drawing; with it on, `button_look`, `panel`, `row_box`, `tile`, `field`, `badge`, `card_slot` and the board's `zone` draw the mobile-game versions, and `draw::pressed(r)` says a finger is down in `r` (for sinking buttons and tiles). Phone pieces: `medallion`, `plate`, and in `phone_board.rs` `score_gem` (desktop uses it too), `hud_stats`/`Mini`, `turn_banner`. Home's settings pickers are `ph.sheet` (`Btn::PhSheet(k)`, 0 closes; picking a value closes it). Haptics: `platform::haptic`, fired from `Sound::play` by Sfx (even when muted), rate-limited.
- **Touch:** `phone::touch()` (iOS, `RB_TOUCH=1`, or any touch event seen; per thread). With touch, hover exists only while a finger is down, `pick` takes the nearest hit within 12 points, a long press opens the reader (`hold_reader` in games, `hold_cat_reader` on menu screens), and right-click actions have a visible button instead (the − on cards in the builders).
- **Fingers on the game board (`app/touch.rs`):** in `Screen::Game` with touch, input skips egui's clicks and drags (egui turns a long press into a drag, which once made holding a card play it). `touch_input` keeps a `Grip` (where it went down, what on, how far it moved) and decides: a tap (≤ `TAP_SLOP` 10 pt, < `HOLD_READ` 0.35 s) goes to `on_hit` as a click; held still it's `Read`; on your hand it's `Hand` (reader at once, slide to read, `card` = the one that comes up); pulled above the hand it's `Fling(uid)` (`self.drag = Hand(uid)`; `fling_drop` plays it on its target / place / anywhere for a card with no choices, back in the hand puts it away); your ready units dragged are `Move` (`move_drop`). Lifting from Read/Idle does nothing. `touch_tap` says whether this frame's lift is a tap (the drawer uses it too). `drop_dest`/`drop_over` find the place under the pointer for the highlight; `fling_hint` is the pill by the finger. Ability buttons are `ability_bubbles` beside their object (not in `sel_tray`). Hand cards keep their slot as the hit rect while touched. Tests: the `Finger` harness in `app/tests.rs`. Screenshots: `RB_SCENE=board RB_FINGER=card|aim|read|ability`.
- **Try it on desktop:** `RB_WINDOW=393x852 RB_TOUCH=1 RB_SAFE=59,0,34,0` (upright, with the notch and home bar insets) or `RB_WINDOW=852x393 RB_TOUCH=1 RB_SAFE=0,59,21,59` (sideways). `RB_PH_SUB=k` opens a phone tab, `RB_PH_SCROLL=y` starts pages scrolled. `RB_FAKE_CLIPBOARD=text` is what Paste reads on desktop.
- **Check phone UI changes** with screenshots at 393×852 and 852×393 (and 375×667 for the smallest phone), `random_touch_on_a_phone_never_breaks`, `phone_pages_never_block_the_tab_bar` (a page with no dialog open must register no modal hits: a modal hit holds back every other tap, tab bar included), and `layout_audit` (ignored test: tap targets that overlap, are smaller than 30 points or leave the safe area, per screen and size; overlaps of a backdrop or a card's own − button are by design).
- **Linking:** `cargo rustc ... --crate-type staticlib -- --print native-static-libs` lists what `librbapp.a` needs (frameworks UIKit, Foundation, CoreFoundation, CoreGraphics, QuartzCore, Metal, Network, Security, SystemConfiguration, AVFAudio, AudioToolbox, CoreAudio; libs resolv, objc). `ios/project.yml` links them all; keep it in step when a dependency changes. The staticlib builds here with the stub SDK if `CARGO_TARGET_AARCH64_APPLE_IOS_LINKER` points at a stand-in (iroh-relay also builds a dylib, which needs a linker).
- **Scenes:** apps built with the iOS 27 SDK must use the scene life cycle or they don't launch. winit 0.30 has none, so `ios/Riftbound/Info.plist` declares a scene (`RBSceneDelegate`) and `main.m` swizzles `-[UIWindow initWithFrame:]` to put winit's `WinitUIWindow` in it (or holds it until the scene connects). winit's lifecycle still works because UIKit posts the `UIApplication…Notification`s in scene apps too. Remove both when eframe's winit supports scenes.
- **Screen size:** winit 0.30's iOS `inner_size()` is the safe area, which eframe uses for the wgpu surface while egui-winit lays out over `outer_size()`; the surface was stretched over the screen (found on a real iPhone: ~10% too tall, tab bar cut off, taps off target). `vendor/winit` returns the whole window for `inner_size`/`inner_position`; content stays out of the notch through egui's safe-area insets (`phone::safe`).
- **Keyboard:** winit sends the on-screen keyboard's Return as the character "\n", which egui-winit drops; `vendor/egui-winit` (patched in the workspace `Cargo.toml`) maps it to Enter. Sideways, the keyboard covers the lower half of the screen: the import box's text area sits above it, its name field doesn't.
- **Sound:** `platform::ambient_audio()` sets the Ambient audio session category before the sound thread opens the device, so the app's sounds mix with the user's music and follow the silent switch.
- **Backgrounding:** leaving the app mid-game saves a snapshot of the replay (`snapshot_live`) and keeps recording; the finished game is saved over it. Saves of decks, replays, league, puzzles, collection and speed results are written to a `.tmp` file and renamed, so being closed mid-write never leaves half a file.

## Updates (`content.rs`, `app/updates_ui.rs`, `.github/workflows/iphone.yml`, docs/UPDATES.md)
- **Live content:** `content::load_at_start()` is the first thing `App::blank()` does: it reads `content/` in the data folder (manifest + files, size and SHA-256 each, `min_app`, the engine's `check`), hands it to `rb_engine::content::set`, or moves a bad set to `content.bad/`. A set whose `stamp` is older than the build (`RB_BUILD_TIME`) is deleted quietly: the app's own data is newer. `Live` holds what's in use, what's downloaded (`pending`, used next start) and a background check (`start`, `start_if_due` every 6 h, `poll` each frame → `poll_content` toasts). `check()` downloads to `content.next/`, validates, then swaps it in. The address: `content_state.json`'s `url` (Updates › Paste Address), else `RB_CONTENT_URL` baked in at build time. `RB_NO_CONTENT_CHECK=1` skips the automatic check. Tests run a tiny HTTP server (`a_check_downloads_a_newer_set_and_skips_an_older_one`).
- **Updates panel:** `self.upd` (a modal over any screen; `Btn::Upd(k)`, 5 opens it from the phone's More sheet or the desktop link under Play). `RB_SCENE=updates` opens it.
- **App builds:** `ios/build.sh ipa` makes an unsigned `ios/build/Riftbound.ipa` (xcodebuild `-target`, `CODE_SIGNING_ALLOWED=NO`); `MARKETING_VERSION`/`CURRENT_PROJECT_VERSION` come from `RB_VERSION` (Cargo.toml) and `RB_BUILD`. The workflow (`iphone.yml`, named **Apps**): `content` (Linux: where to publish, the content set), `ipa` (macOS), `windows` (Windows: `Riftbound-Windows.exe`; `crates/desktop/build.rs` puts `assets/icon.ico` in it with `winresource`, a failure there only costs the icon), `mac` (macOS: `tools/build_mac.sh`, a universal `Riftbound.app`, ad-hoc signed, `Riftbound-Mac.zip`; icon from `assets/icon-mac.png`), `publish` (Linux, main only, needs `content` and `ipa`, takes whichever desktop builds succeeded: GitHub release, `tools/sidestore_source.py` writes `apps.json` keeping 10 builds, icon, index.html with the downloads; to Pages or to the `UPDATES_REPO` repository with `UPDATES_TOKEN`), `pages`. Run by hand on a branch it only builds. All three builds get `RB_CONTENT_URL`, `RB_BUILD` and `RB_BUILD_TIME`. The desktop window icon is `assets/icon-256.png`. Untested here (no macOS); check the first run's log. The GitHub repository (CShade-dev/riftboundsim) is SHA-256 (64-character commit IDs; GitHub's Dec 2026 preview): use `actions/checkout@v6` (6.0.3+ reads SHA-256 repos; v4 fails with "couldn't find remote ref"), and expect other tools to need SHA-256 support.
- **Play a Friend** compares `build_tag()`, which hashes the card data, so two apps with different content sets are told they're different versions.

## Matches (`rb_engine::matchplay`, `app/match_ui.rs`)
- Every game goes through `start_match` → Setup screen (battlefield pick, first player) → `launch`. A game gets each player's chosen battlefield by passing a `DeckList` with just that one (`matchplay::with_bf`).
- Best of 3: `Match` tracks wins, battlefields used (no repeats), who chooses first (the loser, TR 407.4) and both decks as registered vs after sideboarding.
- The AI's battlefield pick and sideboarding run on a worker thread (`prep_ai`). It must only see your legend, the battlefields you've played and your shown cards (`opponent_model`). Never pass it your real decklist or your pick.
- `start()` (autoplay, tests) picks your battlefield at random and waits for the AI.

## Replays (`rb_engine::replay`, `replays.rs`, `app/replay_ui.rs`)
- A replay is both decks (card codes, not catalog indices), the seed, who went first and every input (`Input::Act` / `Input::Ans`) in order. The engine is deterministic, so `Replay::states()` rebuilds every position. `examples/replaycheck.rs` checks that across levels and meta decks.
- `Game.rec` records while on (`rec.start()`; `launch()` turns it on). **Cloning a game drops its recorder** so the AI's look-ahead copies never add to it. So never apply a move by replacing a recorded game with a modified clone (`*g = copy`). Work out the answer on the copy, then `dispatch` / `answer` the real game, as `ai_step_with` does.
- `dispatch` records only what it accepted. `answer` records once the prompt is taken, even if the action then fails, because the prompt is gone either way.
- `poll_live()` saves when the game ends or the screen leaves it; `on_exit` saves a game in progress. `replays::save` keeps the newest 50 plus starred. Tests write to a temp folder, never the real one. The same goes for decks, the meta cycle and caches: `library::data_dir()` is a temp folder under `cfg!(test)`. Tests that set `RB_DECKS_FILE` take the `DECKS_FILE` lock, because env vars are shared across threads.
- The viewer reuses `draw_game` with `screen == Replay`: no modals (a banner says whose choice it is), the sidebar is `draw_replay_side`, and nothing is playable. `Viewer.stops` skips passes that changed nothing.
- Log thumbnails: `card_in()` finds the first whole card name in a line, from the cards in this game (`set_names`). It's UI only; log entries don't carry ids.

## Playing a friend (`link.rs`, `app/mp_ui.rs`)
- **Connection** (`link.rs`): iroh 1.6 (QUIC + TLS 1.3, n0 relays and address lookup; `Reach::Local` = no relays, for tests). A thread runs a tokio runtime; the UI talks to it through `Link` (`send` / `poll` / `close`) and gets `Ev`s.
  - Code = `RB1-` + base64url(JSON {host address, 16-byte secret, host name}). The host checks the secret, `PROTO` and `build_tag()` (app version + replay version + card-data hash) in `Hello`, else `Refuse`.
  - Frames are a u32 length + JSON `Msg`. Pings every 4 s, 20 s of silence = lost. A dropped guest redials for 2 minutes with `resume`; the host keeps accepting and reports a returning guest as resumed. A deliberate close (Bye, or close reason "bye") is `LEFT`: the guest stops, the host waits.
- **Lockstep, host-ordered** (`mp_ui.rs`): the host is seat 0, the guest seat 1 (`App.seat`, `seats()`). Every move goes through `submit()`.
  - The host applies its own moves and sends `Input{n, input, hash}`. Guest moves arrive as `Propose`, are applied (or `Reject`ed) and echoed as `Input`.
  - The guest checks a move on a clone, sends `Propose` and waits (`awaiting`); it only ever applies the host's `Input`s. After each, `state_hash()` must match or it sends `NeedResync`; the host answers `Resync` (match state + the game's `Start` + every input) and the guest rebuilds with `mp_launch`.
  - `state_hash` doesn't cover a pending prompt's snapshot: answering re-runs the action from it, so damage made while a prompt is open can vanish. The desync test corrupts between prompts for that reason.
  - Concessions are ordered by the host too. `Concede` carries match and game numbers and is resent on every reconnect until it's through. The first one the host sees stands and is echoed back; if the host's game already ended on the board, it sends a `Resync` instead. The guest takes the host's verdict and fixes its score if needed (`settle_conceded`, `reconcile_result`). A conceded guest ignores later `Input`s; `Resync` carries `conceded`.
  - **Everything the host sends is tied to the match it belongs to** (QA pass 6 found each of these):
    - `Begin` is numbered (`Mp.matches`); the guest ignores one it already has.
    - `Resync` carries match and game numbers, and the guest only rebuilds the game it's on. Each app keeps its own score from the games it saw finish; a rebuilt game that was already counted stays counted (`recorded = results.len() >= game`).
    - The host keeps the last finished game (`Mp.last`, also captured as it's left by Next game or Back to lobby), so a guest that dropped one move short can still finish it after the host has moved on.
    - On every reconnect the host resends `Begin`, `Catch` (where the match stands: score, battlefields, the guest's deck, pick and first-player choice) and the game. A guest that's behind (a fresh app, or one that missed the next game's start) catches up; one that isn't ignores it.
  - **The host accepts connections all the time** (an acceptor task feeds `handshake()`d guests into the session). A rejoin from a fresh app takes over from the stale connection at once, instead of after the 20 s silence. The guest's `Hello.resume` says whether it's the same app redialling; `Ev::Connected.resumed` passes that on.
- **Both players are human** (`Player.human`, `Game::is_you`). Names are from each screen's side (`["You", friend]` or `[host, "You"]`); `Replay.humans` and `Replay.seat` make the replay rebuild the same and show your side. Replay files get `-s1` for seat 1.
- **The match** reuses `Match`: the friend's pick goes into `m.ai` (`AiPrep`), `prep_ai` never runs. Picks (`Pick`), first-player choice (`First`) and sideboarded decks (`Deck`, checked with `same_pool`) carry the game number; the host starts once it has both, with a fresh secure seed. Repeats are harmless, so a reconnect just resends them.
- **Tests:**
  - `two_friends_play_a_best_of_three` runs two `App`s joined by `Link::pair` (in memory, JSON round-trip, `Wire::cut/restore`) through a Bo3 with sideboarding, a forced desync, a drop and a concession.
  - `friend_matches_survive_a_bad_network` uses `Link::sim` (`SimNet`: the test steps it, delays messages in order, cuts lose what's in flight, `new_guest()` replaces the guest's app). It plays full matches with random decks, formats, picks, sideboarding, concessions, drops and fresh-app rejoins, and checks sync whenever both are caught up, agreeing scores once the network is quiet, no stalls, and replays. Widen it with `QA_MP_SEEDS=300 QA_MP_SEED=1 QA_MP_DROP=0.01 QA_MP_REJOIN=0.001`. Game seeds come from `TEST_SEEDS`, so a seed reproduces.
  - `a_real_connection_on_this_machine` covers the real iroh link: wrong secret, messages, a dropped line coming back, a frozen app replaced by a fresh one, the host leaving.
  - `random_input_never_breaks_the_app` and `random_input_with_a_friend_never_breaks` drive the real `ui()` headless (`eframe::Frame::_new_kittest()`, `ctx.run_ui`) with random clicks, drags, keys, typing, pasting and scrolling, plus jumps into hard-to-reach scenes. They fail on any panic or a screen with nothing behind it (`ui_ok`). Widen with `QA_UI_SEEDS=6 QA_UI_STEPS=3000 QA_UI_SEED=10`.

## Free-for-all and 2v2 (`game::Mode`, `app/table_ui.rs`, `app/party_ui.rs`)
- `Mode { Duel, Ffa3, Ffa4, Duo }`; `Game::with_mode(decks, names, seed, first, mode)` (seats in turn order; 2v2 teams alternate, `team_of(seat) = seat % 2`). `with_decks` is Duel and keeps the old RNG order (bfs, then first), so 1v1 seeds and replays are unchanged; multiplayer settles first, then each seat in turn order puts a random battlefield in (War/2v2 skip the first player's). First turn: the first player skips their draw, `prev_seat(first)` channels 3.
- Seat helpers on `Game`: `foe`/`same_team`, `ally`, `opps` (live, in turn order), `next_seat`/`prev_seat` (skip `out`), `leader_foe`/`trailing_foe`, `friendly(me, ctrl, src)` ("friendly" text counts a 2v2 teammate; "you control" doesn't: decided by the card's text containing "friendly"), `add_points` (team-wide), `team_scored`, `bf_open(pi, bi)` (combat only between two players; a teammate's units close a battlefield), `pick_opp(pi, why)` (asks with `Req::Mode` "Choose an opponent …" when there's more than one; the AI hurts the leader, gifts the one behind). Most enemy checks in the engine and scripts are `foe(...)` now; P::Opp outside Draw/Discard/Burn means the leader.
- Passing: a chain resolves and a showdown ends after `live().len()` passes in turn order; focus and priority go to `next_seat`. `ally_held` is the 2v2 471.1.a set, taken at the turn player's scoring step. Burn out and Zero Point Inflection give the point to `trailing_foe` (the rule says the player chooses; nearly always the right pick).
- `Action::Concede` (any time, recorded like any move; undoes a half-finished action first): Duel/Duo end the game, FFA removes the player (`out`, their objects and owned cards gone, chain items countered, turn/focus/priority move on). The conceded player's battlefield stays as it was (no token battlefield).
- Replays carry `mode` and per-seat Vecs (old files read as 1v1). Stats skip `mode != Duel`.
- App: `Table` (mode, `Seat { who: You|Ai|Friend, lib, deck, level }`, `net`), `Screen::Table`, format 2 on the menu. `launch_table` / `begin_table_game`; `table_tick` runs AI seats (worker thread like 1v1) and auto-passes for you; every human move goes through `submit`, which routes table games to the host. Board: `draw_game` with `multi` draws the other seats as top columns, colours from `table_ui::seat_col`, CLOSED on shut battlefields. `score_pulse` is a Vec.
- Online tables: `link::party_host(name, reach, max)` → `PartyLink` (events tagged with a friend id; friends keyed by the `#key` `join` appends to the name; a reconnect keeps its id, and only the current connection's end is reported). `Msg::Party(PartyMsg)`: Lobby (per friend, with their seat), Deck, Full, Start (first seat settled by the host), Input (hash on the last of a batch), Propose, Reject, NeedResync, Resync, Lobbied. A guest joins through the normal 1v1 Join; the first Party message turns its `Mp` into a table (`party_adopt`). The host hands a gone friend's seat to the AI from the side panel (`TblToAi`). Tests: `PartyLink::sim` (in memory), `a_real_table_on_this_machine` (iroh, local), `friends_at_an_online_table` (three apps, a forced resync).

## Sound (`sound.rs`)
- `Sfx` (24 sounds): shipped takes in `assets/sounds/` (Kenney CC0, built by `tools/build_sounds.sh`), embedded with `include_bytes!` via `takes!`, played round-robin (`next_take`); `synth` is the fallback if a take won't decode; a file named `<sfx.file()>.{wav,ogg,mp3,flac}` in `sounds_dir()` replaces one. A `sound` thread owns the rodio `MixerDeviceSink`; with no device (Xvfb, tests) nothing plays. `Sound::play` rate-limits repeats (`gap`), honours mute/volume (saved in `sound.json`), and keeps `played` for tests.
- Hooks: `App::changed` maps `FxKind` (Play by card type, Dmg, Die, Conquer over Score, Turn, Draw/Channel for you, Hide, Move, Combat) and the winner (Win/Lose, team-aware); any `Hit::Btn` click; a refused move (Error). `FxKind::Combat/Conquer/Channel` are new engine effects.
- The sandbox builds rodio with a pkg-config shim for ALSA (`/usr/local/lib/pkgconfig/alsa.pc` + `libasound.so` symlink); alsa-sys ships its bindings, so no headers are needed.

## Theorycraft (`rb_engine::theory`, `app/theory_ui.rs`)
- `build(legend, core, extra)` starts from the closest list (same-legend meta list > web list > starter deck > same-domain meta list), drops what `fits()` rejects (domains, bans, other champions' Signatures, unscripted), locks the core at exact copies, and trims/fills by how often similar lists play each card.
- `build_from(.., start)` / `run_from(.., start, ..)` start from a list you chose (label, deck) instead of ranking sources: a legal 40 comes out unchanged (main, champion, runes, battlefields; test `a_chosen_list_is_the_starting_list` checks every bundled meta and top list), a short one is filled, core copies still win. `run_from` puts the list's sideboard and printings back on the result if still legal; `Report::from` holds the label. The app's Start from tab (`Theory::start: StartDeck { idx, name, deck }`, a snapshot) offers every library deck; picking one sets the legend, choosing another legend lets it go, and it counts toward `stale()`. The CLI `--list` uses it too.
- Tuning choices go to 8 h (`TUNE`), games per swap 4 / 8 / 16 (`PER_SWAP` → `Settings::tune_games`). The run thread holds `awake::KeepAwake` (Windows `SetThreadExecutionState`; macOS `caffeinate -i cat`, Linux `systemd-inhibit … cat`, which end when the pipe closes); off in tests and with `RB_NO_KEEP_AWAKE`.
- `run()` tunes with single swaps judged on common seeds plus a confirmation batch, then tests the starting and tuned lists on the same fresh games and keeps the tuned one only if it holds up. It runs on its own thread; the UI reads `Shared` (progress, games, result) and sets `stop` / `cancel`.
- Hard AI on both sides of every game, tuning and final test (`theory_ui::LEVEL`, `Settings::level`, default Hard; the report records it). Hard is ~5 s a game per core vs ~0.02 s for Normal, so tuning choices are minutes and play checks `quit` every step: Finish now, Cancel and the tuning clock stop mid-game, and a cut-short game or comparison doesn't count. Tests, the `theory_results` scene and `theoryqa` play Normal so they finish (`Theory::level` is Normal under `cfg!(test)`). Bo3 between-game decisions (`matchplay::rate`) stay on Normal. Don't present the numbers as tournament odds.

## Goldfish (`rb_engine::goldfish`, `app/goldfish_ui.rs`)
- The opponent is the Viktor starter (its legend never acts by itself) on one of your other battlefields. `dummy_step` keeps its hand and passes/ends turn; it turns down anything optional (yes/no offers like Card Sharp's Gold token, optional picks) and other prompts aimed at it go to the AI. A card of yours can still make it play one (Promising Future plays a unit for each player, "ignoring its cost"), so tests check the log ("Goldfish plays" only with "ignoring its cost"), not an empty board. "Turn" in goldfish numbers is your turn (`Player::turns`), and a win by holding at the start of your turn counts that turn.
- The speed test uses the Normal AI (Hard is ~1 s a game, Normal ~3 ms), seed 1, half going first, battlefields rotated, so the same list gives the same result. Results are keyed by the list's cards (`goldfish_ui::key`), not its name; bump `SPEED_VERSION` when the AI or goldfish rules change enough that old numbers mislead.
- A goldfish game sets `App::goldfish`; anything that starts another game (match, friend, scene) clears it. Its replay label starts with "Goldfish", which keeps it out of Stats.

## Collection (`rb_engine::collection`, `app/collection_ui.rs`)
- `parse` is deliberately loose (lists, codes, TTS strings, CSV/TSV with a header in the first 5 lines). A real Runes export is in `engine/tests/data/runes_export.txt` (`x4 - OGN-001 / Name`, foils `F`); `tests/collection_real.rs` must keep reading all of it. When a line has a code, the code decides over the name. Unknown lines are reported, never fatal, unless nothing at all is read.
- Runes count as owned when the export has no rune cards. `missing` counts legend, champion, main, battlefields, runes and (optionally) the sideboard.
- Theorycraft's `build_owned` / `run_owned` cap copies at what you own (`cap(c, have, owned)`); core cards stay as asked with a note; owned battlefields first; an unowned champion only when you own none.

## Sealed League (`rb_engine::sealed`, `app/league_ui.rs`)
- Sealed rules (CR 602) live in `sealed::validate`, not `Deck::validate`: 25+ main, ≤3 domains (the deck's domains are its Legend's plus every card's), copies ≤ the pool, Legend and Chosen Champion optional and unmatched, 12 runes, no ban list. Battlefields aren't in the deck: one is picked per game (pool copies, each once per match, plus blanks).
- "No Legend" and "Blank Battlefield" are synthetic catalog cards (super `Blank`, keys `BLK-*`, empty scripts) appended after the tokens. `is_token()` is true for them so lists, packs, theorycraft and the builder never show them. `sealed::to_list` uses "No Legend" for a missing Legend *and* a missing champion (it's never in the main deck); `sealed::bare` checks for both and the game draws 1 extra at the first Beginning Phase.
- Packs: `open_pack` (7 C, 3 U, 2 R+ with Epic at 0.11, foil C .55 / U .30 / R .11 / E .04). Set membership is a plain printing `SET-123` (reprints count in both sets; alt arts don't). Opponents: `random_pool(your pack count)` then `auto_build` (rates every identity of 2–3 domains with or without each pool Legend; `value()` is a rough Limited score), battlefields from its pool padded with blanks.
- `League` (serde, card keys not indices) holds the opened packs, deck, record, prizes and the match in progress (`Current`: opponent deck, games, battlefields used). `record_game` decides the match (2 wins), pays 1 pack + 1 for a win, and the run is over at `LIVES` (3) lost matches with nothing in progress. Saved to `league.json` after every change; `nosave` for scenes and tests.
- The match itself reuses `match_ui::Match` with `league: Some(opponent name)` and `bf_left` (your options): Setup and Game screens as usual, AI level forced to Normal (`App::ai_level`), `record_game` forwards to the league, and Next game / Quit / Menu go back through `league_after_game`. Each game rebuilds the Match from the run (`league_play`), so between-game rebuilds and app restarts share one path.
- Pack opening (`app/pack_ui.rs`): `PackAnim` on `LeagueUi.pk` (reset by `LgNext`/`LgAll`/new packs). `Rip::Sealed` → `pack_tear` (drag over 70% of the pack's width, a click or Space) → `Rip::Tearing` for `TEAR_SECS` → `Rip::Open`; `pack_flip` takes one card off the stack (a click while tearing skips to Open). `pack_tick` runs every frame: ends the tear, drives Reveal all (0.24 s a card, 0.9 s after a Rare/Epic) and plays queued chimes (`sounds`, due half a flip later as the face turns up). The face-down top card glows by its rarity (`hint`); the foil is the 13th card. `RB_PACK_DEMO=t` tears at t seconds and reveals all, for screenshots of the motion. Sounds: `PackTear`, `CardFlip`, `RevealRare`, `RevealEpic`, `RevealFoil`.

## Meta updates (`rb_engine::meta`, `app/meta_ui.rs`)
- `meta::entries()` is the installed update if there is one, else `bundled()`. `install` leaks the new list (updates are rare) so `&'static` slices held elsewhere stay valid; the app reloads the library right after (`reload_library`, which follows meta picks by legend and resets the cycle). `meta_update.json` is installed before the library loads at start.
- `propose` ranks legends by placing weight (1st 8, 2nd 6, top 4 5, top 8 3, top 16 2, top 32 / "Best of" 1.5, else 1) over web tournament lists (riftdecks.com, and Piltover Archive lists with a placing in the title) and picks each one's best legal list, preferring fully scripted ones.

## Top decks (`rb_engine::top`, `topdecks.rs`, `app/top_ui.rs`)
- One list per legend in `decks/top/manifest.json` (kind `best-of` or `community`); a test checks every legend in the catalog has one, legal now, with where and when. Library names are "Top: <legend>", with the title kept for legends that share a name (both Master Yis).
- Like the meta: `top::entries()` is an installed re-pull or `bundled()`; `top_update.json` installs before the library loads; `reload_library(old_meta, old_top, new_cycle, now)` follows meta and top picks by legend. Tests that install must hold `DECKS_FILE` and uninstall.
- `top::choose(found, community, current)`: per legend the first legal Best-of in `found` (newest article first), else the first legal community list, else keep the current one (flagged `stale` if it's illegal now). `changed` covers a new source; `new_cards` only different cards.
- `topdecks.rs` reads `https://playriftbound.com/en-us/sitemap_loc.xml` (robots allow all), then each Top Decks / Best-ofs article. Each deck is a `<table>`: player, "Legend Rank: 1/24", "Overall Ranking: #N", then the list under `Legend:`/`Champion:`/`Main Deck:`/`Battlefields:`/`Rune Pool:`/`Sideboard:` labels, one `3 Card Name` per `<br>`. Fallbacks: split the page text at "Legend Rank" when there are no tables, and unescape embedded `\u003c` data when the page has the article only in a script. The tests build articles in that layout from the bundled lists; it hasn't been run against the live site from here.
- `decks::import` reads Riot's layout: a card on its label line (`Legend: X`), `Rune Pool:`, a dropped plural s ("Trapping Ground") and punctuation slips ("Hunter's Circle" for Hunters' Circle, "Sona Harmonious").
- `Deck::banned()` includes the sideboard (a banned card can't be registered there either).
- Piltover Archive titles go through `top::plain` (emoji and 【】 brackets aren't in the fonts).

## Web decks (`webdecks.rs`)
- Sources in order: Piltover Archive (robots allow `/decks?page=N` and deck pages; `/api/` and filtered searches are off limits), then riftdecks.com.
- Piltover Archive (checked Dec 6, 2026): list pages link decks as `/decks/<uuid>` (it used `/decks/view/<uuid>` before; `pa_links` reads both, also inside embedded data with `\/` escapes). A deck page's code is the deck-builder link's `code=`, else any run of code letters that imports as a playable list; with no code at all, `pa_images` reads the list from the card pictures (`/cards/OGN-247.webp`, a `×6` after the picture, sections from the h-headings). `tests` hold a real page's code.
- Pasting a Piltover Archive link into Import deck works: a deck-builder link carries its code (no request), a deck page is read once in the background (`link_of`, `read_link`, `link_result`).
- `net::fetch` asks honestly (`user_agent()`: "riftbound-sim/<version> (personal Riftbound practice app)", no browser disguise), waits 25 s, and tries once more after a timeout, a dropped connection or a 502-504 without a browser check. Refusals (403, 429) are never retried. A failed daily read is tried again an hour later (`tried`). Offline errors read as sentences (`short_err`).
- Byte offsets: never index a page with offsets found in `s.to_lowercase()` (some letters change length, "İ"); use `to_ascii_lowercase()`.
- riftdecks.com answers apps with a Cloudflare browser check (403) for many people, and its robots.txt warns off scrapers building competing services. Ask once, honestly (the user agent says riftbound-sim); on a refusal, report it and stop. Don't add header spoofing, TLS tricks, proxies or headless browsers to get past it.
- `net::fetch` returns any status with the server header and a Cloudflare-check flag; `describe` turns it into a sentence. `crawl` takes the fetcher as a parameter so the whole read is tested offline.
- Tests that install a meta must hold `DECKS_FILE` and uninstall afterwards (the UI fuzzer does this per seed): it's global.
- Friend matches: the host sends its match id in `Begin { id }` (serde default 0 for older builds) so both sides log one match; stats group matches by (id, seat).

## Scrolling
Every scroll area records its limit when drawn (`Frame::bscroll` is `(rect, key, max)`, the deck library uses `scroll_max`), and input clamps to it, so scrolling past the end can't store up dead scroll. New lists must do the same.

## AI
Easy / Normal / Hard. See `docs/AI.md`. Normal is a heuristic player with tunable `AiParams` plus smart habits (`AiParams::smart`: whole-turn look-ahead, mulligans by trying, ambushes and flips, choices by look-ahead). Easy is `SMART_BEGINNER` (beginner habits, deterministic: no random blunders). Hard guesses the opponent's cards (`belief.rs`) and plays candidate moves out six turns in guessed worlds with successive halving for about `think_ms` (0.8 s).
- **Nothing peeks.** Every look-ahead (Normal's quick ones too) plays in a guessed world: `ai::guess_world` / `ai::determinized` → `belief::redeal`, which only uses public cards, counts, the known lists and the opponent's `Game::tells`. `SMART_PEEK` (and `determinized_exact`) exist only to measure the old behaviour; never ship them. A test (`belief::guesses_dont_peek`) checks that changing the opponent's real hidden cards doesn't change the guesses.
- **Batch tools use `Policy::quick(level)`** (fixed-work Hard, machine-independent). `Policy::new(Level::Hard)` is the interactive one with a time budget; don't use it in theorycraft, speed tests, comparisons or tests.
- Benchmarks: `coach -- abvs 4 <flags> <flags>` (Normal habits, 3,040 games, a minute), `coach -- hardab n new old` (Hard set-ups vs Normal with think times), `coach -- hardvs n` (new Hard vs the previous release's). Update docs/AI.md with results when the AI or the meta decks change.

## Known simplifications (see docs/RULES_AUDIT.md)
- "You may" choices on triggers are asked on resolution, not when the trigger is put on the chain (383.3.a).
- Hiding is only allowed in the neutral main phase.
- Triggered abilities choose targets as they resolve, not when put on the chain.
- Every card is scripted; the Standard ban list is checked as a warning (`bans.rs`).

## Riot policy
Riot has a developer policy for Riftbound apps (https://developer.riotgames.com/docs/riftbound); custom formats that only work digitally aren't allowed. This is a personal practice tool. Read the policy before making it public or monetizing it.

## Ideas parked for later
- Undo/rewind (`Game` is `Clone`, so take a snapshot before each human action).
- Online multiplayer (the engine is deterministic, so it suits a server-authoritative design).
- Sound effects.
