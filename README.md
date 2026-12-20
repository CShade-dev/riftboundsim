# Riftbound Practice Sim (Rust)

[![Tests](https://github.com/CShade-dev/riftboundsim/actions/workflows/ci.yml/badge.svg)](https://github.com/CShade-dev/riftboundsim/actions/workflows/ci.yml)

A native desktop simulator for the Riftbound TCG, for practicing against an AI. The rules engine enforces the official Core Rules, so the game plays like a game and not a tabletop sandbox. Only legal plays light up, runes are paid for you, and priority passes on its own when you have nothing to respond with.

Current scope: 1v1 Duel, first to 8 points. Every card from all six sets (Origins through Radiance) is in the bundled card data, and you can import any deck. Every card in all six sets is fully scripted and playable. The rules judgement calls are listed in [docs/RULINGS.md](docs/RULINGS.md), and [docs/SCRIPTING.md](docs/SCRIPTING.md) explains the scripting.

![Board](docs/screenshots/board.png)

Every screen sits on a play table: a dark cloth mat, battlefields painted with their own art, runes as cards that turn sideways when spent, deck and trash as piles. Cards travel between zones instead of jumping, hits shake, the dead burn away, and points fly to the score. Design notes and measured contrast: [docs/DESIGN.md](docs/DESIGN.md).

![Menu](docs/screenshots/menu.png)

## Getting around

(On an iPhone the sections are a tab bar instead: see [iPhone](#iphone).) The bar along the top is the same on every screen outside a game: **Play**, **Puzzles**, **Decks**, **Sealed League**, **Theorycraft**, **Replays**, **Stats** and **Play a Friend**. The section you're in is lit. Click any other to go there. Screens inside a section (the deck builder, a meta update, the league's deck builder and pack opening, the free-for-all table) show where they came from before their title, "Deck Library ›", and clicking it or pressing Esc takes you back. A gold dot on Puzzles means today's puzzle is waiting, a green dot on Sealed League means a run is in progress, and a pulsing dot on Theorycraft means a run is going. The sound controls sit at the right end of the bar. A game, a replay, a match's battlefield pick and a friend's lobby once you're connected take the whole window.

Buttons follow one rule each: the single orange button is the next thing to do on that screen, dark buttons with a gold rim are other actions, plain text buttons are small things like copying a code, and a set of options shows the chosen one lit in gold.

## Run it

You need Rust (https://rustup.rs). Then:

```bash
cargo run --release
```

It runs on Windows, macOS and Linux. The first build takes a few minutes while it compiles the UI library.

### Make a Windows .exe

```bat
cargo build --release
```

The app is `target\release\riftbound.exe`. Cards, decks, fonts and rules are built into it, so you can copy that one file anywhere (a desktop shortcut, a USB stick) and run it on any 64-bit Windows PC without Rust. It opens without a console window. Your decks, card art and price/deck caches are kept in `%APPDATA%\riftbound-sim`, not next to the .exe.

## iPhone

The same app runs natively on an iPhone, with every feature: games against the AI, matches, the deck library and builder, Sealed League with pack opening, Theorycraft, replays, stats, Play a Friend and the 3–4 player tables. Hold the phone upright or turn it sideways; every screen has a layout for both. On the phone it looks and feels like a mobile card game (chunky buttons, a playmat, score gems, deck boxes, haptics); the desktop keeps its own look.

![iPhone, upright and sideways](docs/screenshots/iphone.png)

You build it yourself on a Mac with Xcode (free):

1. Install Xcode from the App Store and open it once.
2. Install Rust: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`, then open a new Terminal window.
3. In this folder, run `./ios/build.sh`. It installs XcodeGen with Homebrew if it's missing, builds the app's code for iPhone (a few minutes the first time), makes the Xcode project and opens it.
4. In Xcode, select the Riftbound target, open **Signing & Capabilities** and choose your Apple ID as the team (Xcode → Settings → Accounts adds it). If Xcode says the app ID is taken, run `RB_BUNDLE_ID=com.yourname.riftbound ./ios/build.sh` instead.
5. Plug in your iPhone, pick it at the top of the Xcode window and press Run. The first time, the phone asks you to turn on Developer Mode (Settings → Privacy & Security) and to trust your developer profile (Settings → General → VPN & Device Management).

With a free Apple ID the app works for 7 days, then you press Run again to refresh it. A paid developer account makes that a year. `./ios/build.sh sim` also builds for the iOS Simulator.

**Updates without Xcode.** Put the project on GitHub and every push builds the app there (GitHub Actions, `.github/workflows/iphone.yml`, which also builds the Windows `.exe` and the Mac app and puts all three on the release and the download page); SideStore on the phone offers each build as an update and re-signs it every 7 days on its own. Card data, puzzles and decks also update by themselves, with no build at all: the app downloads them in the background and uses them from the next start (More › Updates). One-time setup: [docs/UPDATES.md](docs/UPDATES.md).

On the phone:

- **Tap** for a click. **Press and hold** a card anywhere (board, hand, deck lists, the builder, the league pool, the log) to read it; let go to put it away.
- **Drag** cards onto targets and units onto battlefields, as on the desktop. Lists and grids scroll with a finger and keep moving when flicked.
- Upright, the sections are in a tab bar at the bottom: Decks, Puzzles, **Play** (the raised button in the middle), League and **More** (Replays, Theorycraft, Stats and Play a Friend). Sideways, they're all in a rail on the left.
- On Play, tap either legend card to change that deck, and tap a setting chip (opponent, AI, who goes first, format) to pick from a list.
- The phone buzzes lightly with what happens (a tap, a card played, combat, your turn, a win or loss), even with the sound off.
- **More › Updates** shows the card data, puzzles and decks in use, checks for new ones, and says where they come from.
- **XP** (Unleashed): each player's XP shows by their score, in jade, when their cards use it. Abilities that spend XP say how much on their button.
- In a game, **☰** opens the log, the rules, chat, Concede and the way back to the menu.
- Your decks, league run, replays and settings are in the Files app under On My iPhone › Riftbound. Copy a desktop `decks.json` in there to bring your decks over.
- Text boxes (import, collection, a friend's code) have a **Paste** button next to them.
- Sounds mix in with music you're already playing, and the phone's silent switch mutes them.
- Leaving the app mid-game saves the game so far as a replay; finish it when you come back and the result counts as usual. If iOS closes the app while it's in the background, the unfinished game stays in Replays.
- A long Theorycraft run or speed test keeps the screen on while it runs, but iOS pauses it if you leave the app.

## Puzzles

![Puzzles](docs/screenshots/puzzles.png)

A new puzzle every day. Each one is a position from a real game where you can force a win, and your job is to find the line. Everything you need is face up; the puzzle never depends on a card you can't see.

| Day | Level | Goal | The opponent |
|---|---|---|---|
| Monday, Tuesday | Easy | Win this turn | Has no cards |
| Wednesday, Thursday | Medium | Win this turn | Hand face up; answers with its best reply |
| Friday | Hard | Win this turn | Hand face up; answers with its best reply |
| Saturday | Medium | Win by the end of your next turn | Hand face up; plays its turn as the Normal AI |
| Sunday | Hard | Win by the end of your next turn | Hand face up; plays its turn as the Normal AI |

- **Playing one:** the normal board, with the goal in a strip over the battlefields. **Restart** puts the position back as often as you like. **Show Solution** plays the winning line move by move; after that, the day doesn't count toward your streak. Ending your turn without winning (or the deadline passing) fails it, and you can try again.
![A Friday puzzle](docs/screenshots/puzzle-game.png)

- **The page:** today's puzzle (or the day you picked), your streak and best streak, and a calendar. Tap any day since the first puzzle (Monday 7 December 2026) to see it and play it. A tick means solved, an eye means you looked at the solution, a dot means tried.
- **Endless:** pick Easy, Medium or Hard and solve puzzle after puzzle; each solve is a point, and showing a solution ends the run. Your best score at each level is kept. It deals puzzles you haven't solved in Endless first.
- The day changes at midnight where you are. Puzzles don't go into Stats or Replays. Your results are kept in `puzzles.json` next to your decks.

646 puzzles come with the app, enough for over a year before any weekday repeats one (Friday has the fewest, 58). (There were 678: 24 came from games where an XP rule was wrong and no longer play out, so they were taken out.) New ones can arrive as live content, without an app update. They were mined from about 2,600 AI games between the meta and top decks: wherever a side could force a win, a solver checked every play, target, move and answer (and, on Medium and Hard days, every reply the opponent had), kept only lines that also win with the decks reshuffled, and rated them by how many decisions they take, how few first moves work and whether the Normal AI would find them. To make more, see `crates/engine/examples/puzzles.rs`.

## Decks

![Deck library](docs/screenshots/decks.png)

- **Pick decks:** on the Play screen, click the YOU or OPPONENT panel to choose a deck for that side.
- **Import:** in the Deck Library, press Import Deck and paste any of these:
  - a Piltover Archive deck code,
  - a Piltover Archive deck link (the app reads that one page) or deck-builder link,
  - a text list (`3 Gust`, `3x OGN-169`, Piltover Archive's export, with or without `Legend:`/`Sideboard:` headers),
  - a Tabletop Simulator list (`OGN-214-1 OGN-214-1 ...`) or a Pixelborn string.
- **Checks:** imports are checked against the deck construction rules (CR 103: legend, Chosen Champion, 40+ cards, 3 copies, Signature cards, Domain Identity, 12 runes, 3 battlefields). Cards that aren't scripted yet are marked, and the deck becomes playable once they are.
- **Export:** copy any deck as a deck code, a text list or a TTS list.
- **Bans:** cards on the current Standard ban list (Nov 23, 2026) are flagged as warnings. They're warnings, not errors, so precon lists with banned cards still play.
- Imported decks are saved in `riftbound-sim/decks.json` in your user data folder.
- **Meta decks:** the library also holds the best list for each of the top 20 legends (post-ban tier list, Nov 2026), marked META. See below.
- **Top decks:** below the meta decks there's one list for every legend (58), named "Top: Kai'Sa". See below.

### Top decks

![Top decks](docs/screenshots/top-decks.png)

Each legend gets the newest **Best-of** from Riot's Top Decks articles (playriftbound.com) that's still legal after the Nov 23, 2026 bans. Best-of means the best finisher with that legend at the event. When the newest Best-of uses a card that's banned now, the next older event is checked, and so on. When a legend has no legal Best-of at any event, it gets a **community list** from Piltover Archive instead: the most-viewed legal post-ban list among the site's trending decks. Rows are marked BEST-OF or COMMUNITY, and the selected deck says where it's from (event, month, player and legend rank, or the community list's title, author and views).

The bundled pull (Dec 4, 2026) has 30 Best-ofs and 28 community lists. The Best-ofs come from the European Championship in Stuttgart (5), RQ Los Angeles (13), Singapore (3), Barcelona (1), Hartford (3), Vancouver (1), Sydney (2) and Lille (2). The legends hit hardest by the bans (Akali, Irelia, both Master Yis, Poppy, Garen, Jinx, Rengar, Kennen, Draven and others) and the new Radiance legends with no qualifier results yet have community lists.

![Top decks update](docs/screenshots/top-update.png)

**Update** (next to Top decks) reads Riot's latest Top Decks articles again. It reads the site map, then each article: up to 16, newest first. Community picks come from the Piltover Archive decks the deck builder reads, in the site's trending order (its robots rules don't allow sorted searches, so the app can't ask for "most viewed"). You see every legend's proposed list marked BEST-OF, COMMUNITY or KEPT (nothing new was found, so it keeps its list), with NEW LIST or NEWER EVENT where something changed. Nothing changes until you press **Approve**. An approved re-pull is saved as `top_update.json`; **Go back to the bundled top decks** undoes it.

### Your collection

![Collection](docs/screenshots/collection.png)

Press **Add your collection** at the top of the Deck Library and paste an export from your collection app. In Runes, export the **All My Cards** binder as text. You can also drop the exported file on the window.

- **What it reads:** plain lists (`3 Gust`, `3x OGN-169`, `Gust x3`, `Gust (OGN-169) x2`), Tabletop Simulator strings, and CSV or tab-separated tables with a quantity column and a name or card code column (set + number columns work too). Foils, alt arts and other printings count as the card itself. The box shows how it read the text before you save, including any lines it couldn't match.
- **Runes:** if the export has no rune cards in it, decks aren't charged for runes (most people don't log basics). Token cards (Recruit, Sprite, Gold) are left out.
- **In the library:** each deck shows **OWNED** or **NEED n**. The selected deck shows how many cards it's missing (sideboard counted separately), roughly what they cost at TCGplayer market prices, and a **Copy shopping list** button. In the card grid, a red `-n` marks each card you're short of.
- **Theorycraft:** set **Cards** to **Only cards I own** and the builder and tuner never use more copies than you have. Cards you locked in stay as you asked (you get a note if you own fewer). Your owned battlefields come first. If you own no champion unit for the legend, it uses the best one and says so.
- Saving replaces the whole collection. It's kept in `collection.json`. **Clear collection** (two clicks) removes it.
- Checked against a real Runes export (`x4 - OGN-001 / Blazing Scorcher`, foils marked `F`): all 447 lines read. The card code decides, so a misspelled name in the export still lands on the right card. If another app's list reads wrong, the lines it couldn't match are listed in the box.

### Goldfish

![Goldfish](docs/screenshots/goldfish.png)

The Deck Library's **Goldfish** strip has two tools for any playable deck:

- **Goldfish:** play the deck yourself against an opponent who does nothing. It keeps its hand and passes; it plays one of your other battlefields, so every battlefield in the game is yours to take. The end screen shows which of your turns you won on and offers **Again · go first**, **Again · go second** (each new game moves on to the next battlefield pairing) or **Back to the deck**. Goldfish games are saved as replays (the newest 20, kept apart from your real games) but don't count in Stats.
- **Speed test:** the Normal AI plays the deck 1,000 times against the same opponent, half going first, with the battlefields rotated. It reports the average turn it wins on (going first and second), how often it wins by that turn, the share of your turns with no card played (dead turns), runes left unused a turn, and a chart of winning turns. Results are kept per list in `speed.json`, so they show again next time and survive renaming the deck. **Stop** ends it early; fewer than 100 games aren't kept.

Against nobody, a deck can conquer both battlefields on turn 2 and hold them after, so most decks win on turn 5 or 6. The useful part is the spread: how often a deck stumbles, and whether a change makes it faster or slower. The Normal AI pilots, so expect a player to be a bit quicker. On the command line: `cargo run --release --example goldfish -- 1000 "Kai'Sa"`.

### Sealed League

![Sealed League](docs/screenshots/league-hub.png)

Practice for a Sealed league. Open **Sealed League** in the bar along the top. It has nothing to do with your collection, and its cards never go into it.

- **Start:** **Open 10 packs** opens 2 packs of each set (Origins, Spiritforged, Unleashed, Vendetta, Radiance). Each pack is the printed layout: 7 commons, 3 uncommons, 2 rare-or-better (an Epic about one time in nine) and a foil of any rarity. The rune/token slot is left out because runes are free in Sealed.
- **Opening packs:** drag across the top of the pack to tear it (or just click it), and the cards come up as a face-down stack. Click, or press Space, to slide the front card off and see the next one big. Commons come first and the rares and the foil come last, like a paper pack. A Rare's back glows gold and an Epic's purple before you flip it, and each lands with its own light and sound. **Reveal all** flips the rest by itself, and **Open all packs** jumps straight to your pool. Prize packs open the same way.
- **Build (Sealed rules, CR 602):** at least 25 cards, up to three domains (a Legend's two count), and as many copies of a card as you opened. A Legend and a Chosen Champion are optional and don't have to match; with neither, you draw one extra card on your first turn. The 12 runes split by your cards automatically, or shift them with − and +. Battlefields aren't part of the deck. The standard ban list doesn't apply. **Auto-build** puts in what the AI would build from your pool, as a starting point.
- **Matches:** each match is a Best of 3 against the Normal AI. Your opponent opened as many packs as you have and built its best deck. Before each game you pick a battlefield from your pool, or a blank one. Each copy is played once per match. You can rebuild between games.
- **Prizes:** a pack for each match and one more for a win. You choose the set for each, open it, then rebuild. The run ends at the third lost match. **Concede match** counts as a loss (you still get the pack for playing).
- The run is saved after every game and pack in `league.json`. Close the app mid-match and **Continue match** picks it up (a game you left unfinished starts over).

![Opening a pack](docs/screenshots/league-packs.png)

![Sealed deck builder](docs/screenshots/league-build.png)

### Meta updates

![Meta update](docs/screenshots/meta-update.png)

Press **Update** next to the meta decks in the Deck Library to build a new meta cycle from recent tournament lists on the web: riftdecks.com lists, and Piltover Archive lists whose title gives a placing. Community lists with no placing aren't counted. If riftdecks.com turns the app away, there may be too few tournament lists for a full meta; the screen says so.

- Legends are ranked by their placings: 1st counts 8, 2nd 6, top 4 5, top 8 3, top 16 2, top 32 or "best of" 1.5, anything else 1. The top 20 are kept. Each gets its best-placed legal list, a fully scripted one when there is one. Lists that break a construction rule or use a banned card are skipped.
- The preview shows each legend's rank, the list, how many lists it had, how it moved against the meta in use (**NEW**, **UP n**, **DOWN n**, **NEW LIST**), which legends drop out, and whether each list plays yet.
- Nothing changes until you press **Approve & use it**. Then the library's meta decks are replaced, your deck picks follow their legend, and the meta cycle starts a new round. It stays locked if any list has cards that aren't scripted yet.
- **Go back to the bundled meta** undoes it. The update is kept in `meta_update.json`.

### Deck builder

![Deck builder](docs/screenshots/builder.png)

Open it with **Build a Deck** in the Deck Library, or **Edit** (**Edit a Copy** for the built-in decks) on any deck.

- **Browse:** search by name, tag or rules text, and filter by type, domain and Energy cost. With a legend picked, the list shows only cards inside its Domain Identity; turn off **Fits Legend** to see everything.
- **Build:** click a card to add it and right-click to remove it, or use + and − in the list. Each card goes to the right zone on its own (legend, Chosen Champion, main deck, battlefields, runes). The **Adding** toggle sends cards to the sideboard instead. The CR 103 checks update as you go.
- **Prices:** TCGplayer market prices for each card's base printing, from [TCGCSV](https://tcgcsv.com)'s daily copy of TCGplayer data. Shown per card, per section and for the whole deck (sideboard not counted). Updated once a day.
- **Decks like this:** decks from the web, ranked by how many of your cards they share (a matching legend ranks higher). **Load** opens one in the builder, **Save Copy** adds it to your decks, and **Link** copies its page's address. Hovering a card shows how many of those decks play it. The decks are read once a day and kept for offline use; **Refresh** updates prices and decks now.
- **Where the decks come from:** [Piltover Archive](https://piltoverarchive.com) first: recent community decks (its robots rules allow reading them). Each deck page carries the deck's code, which the app reads directly; if a page ever has no code, the app reads the list from its card pictures instead. A placing in the title ("1st", "Top 8", "#7", "Best of") shows on the deck. Then [riftdecks.com](https://riftdecks.com), which has tournament results with placings but turns many apps away with a Cloudflare browser check (403). The app asks once, honestly, and if it's refused it says so and moves on; it doesn't try to get around the block. To use a riftdecks list anyway, open it in your browser, copy the list, and paste it into **Import deck**.
- **Test:** checks each source with one deck list page and one or two deck pages. Each source shows as a chip (✓ with its deck count, or ✗); hover it for what happened (refused, browser check, not found, no internet) and the requests. **Copy** puts the details on your clipboard to share.
- **How it asks:** the app says who it is (riftbound-sim) rather than pretending to be a browser, tries once more after a timeout or a server hiccup, never retries a refusal, and tries a failed daily read again an hour later.
- Both caches (`prices.json`, `webdecks.json`) live next to `decks.json`. If a source changes or blocks the request, the panel says so and keeps the last decks it read.

### Theorycraft

Open **Theorycraft** in the top bar to try a deck idea against the meta without building it by hand.

1. **Legend:** pick the legend to build around. Gold numbers show its place in the top-20 meta.
2. **Start from (optional):** pick any deck in your library (your imports, the starters, the meta decks, the top decks) to start from that exact list. Its legend becomes the legend, and core cards that don't fit it are dropped. Tuning can then change any card except your locked core and the Chosen Champion, and the final test compares the tuned list with yours. Your runes, battlefields, sideboard and card printings carry over. Leave it on **Closest list it knows** to let the app choose. Picking another legend later goes back to the automatic choice.
3. **Core cards (optional):** click cards in the legend's pool to lock them in; right-click takes a copy out. They stay at exactly those copies; nothing else is fixed.
4. **Build & Test:** without a deck picked, the app starts from the closest list it knows: that legend's meta list; else a web list for it (from the Deck Builder's cache); else a starter deck; else a meta list sharing its domains. It drops banned, unscripted or off-domain cards, puts your core in, and fills to a legal 40 / 12 runes / 3 battlefields. A legal deck you picked goes in unchanged.
5. **Tuning:** for the time you pick (off, 5, 15 or 30 min, or 1, 2 or 8 hours) it tries swapping the other cards one at a time. A swap is kept only if it wins more games on the same seeds and then again on new ones. **Games per swap** (4, 8 or 16 per meta deck) sets how many games each try plays: at 4, a try is 80 Hard games, about a minute on an 8-core PC, so 5 minutes tries about 5 swaps and 8 hours about 400. At 16 each try is four times surer about a swap but takes four times as long. **Finish now** skips the rest of the tuning.
6. **Final test:** both the starting list and the tuned list play the same new games against each of the 20 meta decks (10, 20 or 50 per deck). If the tuned list doesn't do better there, you get the starting list.

**Long runs:** the 1, 2 and 8 hour settings are for leaving it overnight. Leave the app open. While a run goes the app keeps the computer from going to sleep on its own (Windows; macOS through `caffeinate`; Linux through `systemd-inhibit`), and lets it sleep again when the run ends. Closing a laptop lid or choosing Sleep still puts it to sleep, and the run picks up again when it wakes.

![Theorycraft: start from a saved deck](docs/screenshots/theory-start.png)

**Cards** limits the build to your collection (see Your collection above). Changing it marks old results as out of date.

The report shows the overall win rate, each matchup with a 95% range, the list (your core in gold, cards tuning added in teal) and what tuning changed. From there you can save the deck (one you started from keeps its name, marked "tuned", or "tested" if tuning didn't beat it), copy its code, open it in the Deck Builder, or set it as your deck or the AI's for a game.

Every game, tuning and final test, is the **Hard AI on both sides**: the strongest level, looking ahead without seeing hidden cards. That makes runs slow. A Hard game takes about 5 seconds per core, so the default final test (800 games: 20 per meta deck for the starting and tuned lists) takes about 9 minutes on an 8-core PC and longer on fewer cores. During the final test the progress line shows the time left. The numbers still show how the deck does in the AI's hands, not a player's. Use them to compare ideas, not as tournament odds. Each matchup shows its 95% range: with 20 games per meta deck that's still about ±20 points, while the overall number is much tighter. Every run uses fresh games, so running again gives a second opinion. A run uses every core but one; it keeps going if you leave the screen. On the command line: `cargo run --release --example theory -- "Jinx, Loose Cannon" "Falling Star:3" --tune 300 --final 20` (add `--level normal` for a quick run, `--tune-games 16` for more games per swap, or `--list mydeck.txt` to start from that exact list).

## The AI

Pick Easy, Normal or Hard on the Play screen.
- **Easy** plays like a beginner: biggest card first, removal on your biggest unit, everything into one fight. It wins about 1 game in 5 against Normal.
- **Normal** plans each move to the end of its turn and mulligans by trying its options on a few likely draws.
- **Hard** works out what might be in your deck from your legend, the cards you've shown and the known tournament and community lists, and reads your plays (a turn you passed with runes up suggests a held reaction). It then plays its best options out two to three turns ahead in those guessed worlds, for about a second.
- None of them looks at your hand, deck or facedown cards. Details and benchmarks are in [docs/AI.md](docs/AI.md).

**Meta cycle.** Turn it on from the Play screen and the AI plays a different top-20 legend's list each game, in a shuffled order with no back-to-back repeats. All 20 lists are fully scripted. The lists, where they came from and AI-vs-AI results are in [docs/META.md](docs/META.md).

![Meta cycle](docs/screenshots/meta.png)

## Card art

Cards show their official art, fetched from Riot's card image server the first time each one appears and saved in `riftbound-sim/art/` for offline play. In the Deck Library, "Download all art" grabs every image up front (about 1,400), and "Card Art: On/Off" switches back to the drawn card frames. Decks keep their alt-art printings. Without internet, any card that isn't cached just uses the drawn frame.

## Matches

- **Format:** on the Play screen, choose **Single** or **Bo3**.
- **Battlefields:** before each game you pick one of your three battlefields. Each card's full rules text is shown, and **Random pick** chooses for you. The AI picks at the same time and never sees yours; both are revealed when the game starts. (The Core Rules use a random pick, 487.5. Tournament Best-of-3 has players choose.)
- **Best of 3:**
  - You can't play the same battlefield twice in a match, so game 3 uses the one you have left.
  - Game 1's first player comes from the menu's *Who goes first* setting. After that, the loser of each game chooses (Tournament Rules 407.4).
  - Between games you can sideboard: click a main-deck card, then a sideboard card, to swap one copy (403.4). **Reset** puts your list back. Your saved deck never changes.
- **How the AI decides:** it picks its battlefield and its sideboard swaps by playing quick test games against its best guess of your deck. That guess uses only your legend, the battlefields you've played and the cards you've shown in earlier games. The meta decks bring 8–10 sideboard cards; the starter decks have none.

## Testing decks against the Hard AI

The Hard AI looks ahead before every move, so these runs are slow and best done on your own PC with all its cores.

```
powershell -ExecutionPolicy Bypass -File tools\hard_test.ps1          # Windows
sh tools/hard_test.sh                                                 # macOS / Linux
```

This plays the four Teemo lists in `decks/` against all 20 meta decks, 50 games each (1,000 per list), with both sides on Hard. It prints each list's win rate and a matchup table, and saves them to `hard_results.txt`.

- **Options:** `-Games 100` for tighter numbers, `-Me normal` to keep your lists on Normal. On macOS/Linux: `sh tools/hard_test.sh 100 normal hard`.
- **Your own list:** add it to the command directly, with `--me hard --opp hard` to put both sides on Hard:
  `cargo run --release --example compare -- --games 50 --me hard --opp hard decks/teemo_best.txt my_deck.txt`
- **Saving a list from the app:** copy it as a text list from the Deck Library into a `.txt` file.
- **Time:** about 5 seconds of CPU per game with both sides on Hard, about 2.5 with one side. On an 8-core/16-thread PC, 1,000 games take about 5–10 minutes per list.

## Stats

![Stats](docs/screenshots/stats.png)

Open **Stats** in the top bar. Every finished game against the AI or a friend is logged in `results.jsonl` (your saved replays are read in too, so older games count). Filter by opponent (all, AI, friends) and time (all, 30 days, 7 days), or click one of your decks to see only it.

- **Tiles:** games, win rate, going first, going second, Best of 3 matches won, and average game length.
- **Tables:** your decks, your battlefields, and matchups by the opponent's legend, each with games, record, win rate and the split going first and second. Win rates under 5 games are dimmed. Meta decks are grouped by legend ("Meta Kai'Sa"), so their games stay together when the meta is updated.
- **Recent form:** your last 30 games as wins and losses, plus your last 10.

## Replays

- Every game is saved when it ends, or when you leave it. The newest 50 are kept; **star** a game on the Replays screen to keep it past that. The × button deletes (click twice).
- **Watching:** **Next / Back** step one move at a time (passes that changed nothing are skipped), **Turn** jumps a whole turn, the turn chips jump straight to a turn, and **Play** steps on its own. Keys: ← → move, ↑ ↓ (or Page Up / Down) turn, Home / End, Space play/pause, Esc back to the list.
- The log on the right only shows what had happened at that point, and the lines from the current move are lit. Your hand shows which cards were playable then.
- **Opponent's hand** shows the other player's hand and hidden cards. It's off by default so you see what you knew at the time.
- Replays are small JSON files in `replays/` next to your saved decks. The game is rebuilt from its decks, seed and inputs. If a later version changes a rule a game relied on, the replay stops at the move that no longer fits and says so.

## Play a friend

![Play a Friend](docs/screenshots/friend-lobby.png)

Play against a friend over the internet. One of you hosts, the other pastes a code. There's no account or server to set up, and no router ports to open.

1. **Both of you need the same build.** Build the .exe once (see above) and send your friend that same `riftbound.exe`. If the builds don't match, the app says so and won't connect.
2. The host opens **Play a Friend** in the top bar, clicks **Host a Game**, then **Copy Code**, and sends the code (it starts with `RB1-`) over Discord or a text. Keep that screen open.
3. The friend opens **Play a Friend**, pastes the code into **Join a Game**, and clicks **Join**.
4. Both pick a deck from your own libraries. The host picks **Single game** or **Best of 3**. Both click **Ready**.

The first time, Windows may ask whether to let the app through the firewall. Click Allow. If it's blocked, it still connects through a relay, just a little slower.

**In a match:**
- **Battlefield picks** are made at the same time, and neither of you sees the other's until the game starts. In a Best of 3, no battlefield is played twice and the loser of each game chooses who goes first. Game 1 is a coin flip.
- **Sideboarding** between Best of 3 games works the same as against the AI: one card out for one card in.
- **Chat** is in the side panel during a game and at the top of the match screens. It has quick lines (GL HF, Thinking…, Nice play!, GG), and **Enter** sends.
- **Concede** is in the side panel and asks twice. **Leave** on the lobby and match screens also asks twice.
- **If the connection drops,** the joiner's app reconnects by itself for up to 2 minutes and picks the game up where it was. Nobody can move while you're disconnected.
- **If the joiner's app closes or crashes,** reopen it and join with the same code: it's put straight back into the match, with the score, the battlefields already played and the game in progress. This works as long as the host's app stays open. If the host's app closes, the match is over (both of you keep the replays up to that point).
- **A code that doesn't work** (mistyped, or the host's app isn't open any more) puts you back on the Join screen with the reason, and your pasted code is still there to fix.
- **Replays:** both of you get the game in your Replays list, each from your own side.

**How secure is it?** The connection is end-to-end encrypted (QUIC with TLS 1.3, via [iroh](https://iroh.computer)). The code holds the host's address and a random 128-bit room secret. Only someone with the code can join, and only one friend at a time. The relays used as a fallback only pass encrypted traffic along. It is **trust-based, though:** both apps run the full game, so a modified app could peek at your hand. That's fine between friends; don't use it for anything with stakes.

## Free-for-all and 2v2

Three or four players at one table, against the AI or with friends online. On the Play screen, set **Format** to **FFA · 2v2** and press **Set Up the Table**.

![Table setup](docs/screenshots/table-setup.png)

- **Modes** follow the Core Rules:
  - **FFA · 3 players (Skirmish):** 8 points, each player puts one battlefield in.
  - **FFA · 4 players (War):** 8 points, the first player's battlefields sit out and the other three put one in each.
  - **2v2 (Magma Chamber):** 11 points shared by teammates, with seats alternating teams (you and seat 3 against seats 2 and 4).
  - In every mode the first player skips their first draw and the last player channels an extra rune on their first turn.
- **Seats:** each AI seat gets a random meta or top deck (a different legend from everyone else) and its own AI level. **CHANGE DECK** picks one from the library, and **RANDOM AI DECKS** rolls them again. The table won't start until it's legal. In 2v2, teammates can't play the same legend or bring the same battlefield, and Master Yi, Wuju Bladesman is banned (Riot's 2v2 ban list).
- **On the board** the other players sit along the top, each with their points, hand, runes, base and trash, in their own colour. A battlefield shows who controls it by name.

![Four-player free-for-all](docs/screenshots/table-ffa.png)

**Rules that change with more than two players:**
- **Combat is only ever between two players.** A battlefield where two others are fighting, or where a showdown is going on that you're not part of, shows **CLOSED** and you can't move or play units there. A unit an effect would put there goes to its base instead.
- **Priority and focus go round the table** in turn order, and a chain resolves or a showdown ends once everyone has passed.
- **"An opponent" asks which one.** Cards like Mindsplitter, Ashe or Sabotage ask you to choose. Cards that say "each opponent" hit all of them. The AI picks the player closest to winning, except for gifts, which go to whoever is furthest behind.
- **The final point:** to win by conquering, you need to score every battlefield that turn, all three of them.
- **2v2:**
  - Teammates share points, and each battlefield scores once per team per turn.
  - A battlefield your teammate held at the start of your turn can't be conquered by your team that turn.
  - You can't move onto a battlefield where your teammate's units are, or move their units yourself.
  - "Friendly" on a card counts your teammate's units too; "you control" doesn't.
- **Conceding:** in a free-for-all you leave the game, everything you own or control goes with you, and the rest play on (you can watch to the end). In 2v2, conceding loses for your team. Concede is in the side panel and asks twice.

![2v2](docs/screenshots/table-2v2.png)

**Online:** on the table screen, press **Host Online**, then **Copy Code** and send it. Friends open **Play a Friend**, paste it under **Join a Game** and press **Join** (the same steps as a 1v1 game). The app sees it's a table and takes them to it.
- Each friend takes the next AI seat (in 2v2, your teammate's seat first), picks their own deck and presses **READY**. The AI keeps the seats nobody takes.
- The host starts once everyone is ready.
- Your moves go to the host and come back to everyone, the same as 1v1.
- **If a friend drops,** their app reconnects by itself and the game catches them up. If they don't come back, the host gets a button to let the AI play their seat.
- Everyone gets the game in their Replays list. Free-for-all and 2v2 games aren't counted in Stats, which tracks 1v1.

Not in this version: chat at a table, the 2v2 rule that lets a teammate play spells on your turn when you invite them, and the token battlefield that replaces a conceded player's battlefield (theirs stays, abilities and all).

## Sound

The sounds are real card-table recordings (cards sliding and landing, chips, impacts) from Kenney's free CC0 packs, built into the app by `tools/build_sounds.sh`; most have a few takes that rotate. You'll hear cards played (units, spells and gear each sound different), draws, runes, moves, hiding, hits, deaths, combat starting, scoring, conquering, the start of each turn, winning and losing, button clicks, and in the Sealed League a pack tearing, cards flipping and the reveal of a Rare, an Epic or a foil.

- **Volume and mute:** the speaker in the top-right corner of the menu mutes, and the five bars next to it set the volume. In a game, the speaker at the top of the side panel mutes. The setting is saved.
- **Your own sounds:** put a file named after a sound in the `sounds` folder inside the app's data folder (next to `decks.json`). It can be wav, ogg, mp3 or flac, and it replaces that sound the next time the app starts. The names are `click`, `draw`, `play_unit`, `play_spell`, `play_gear`, `hide`, `move`, `hit`, `die`, `combat`, `score`, `conquer`, `your_turn`, `their_turn`, `win`, `lose`, `error`, `rune`, `pack_tear`, `card_flip`, `reveal_rare`, `reveal_epic` and `reveal_foil`. A file that won't play is skipped, and the built-in sound plays instead.

## How to play

- **Playing cards:** click a glowing card, then its target or location, or drag it there. Click a selected card again to play it.
- **Moving units:** click your ready units, then a battlefield, or drag a unit onto one. The battlefield shows a combat forecast before you commit.
- **Passing:** Space or Enter presses the big button (Pass or End Turn).
- **Cancelling:** Esc or right-click.
- **Combat damage:** you always choose how to split your damage. "Kill the most" fills it in for you if you want.
- **XP** (Unleashed): a jade counter by each player's score, when their cards use XP. Hunt, "gain XP" and combats won add to it; abilities that spend it show the cost on their button ("Buff me · 2 XP"); Level 3, 6, 11 and 16 effects are on while you have that much (spending can turn them off again). Hover the counter for which Levels are on.
- **Updates:** the Updates link under Play shows the card data, puzzles and decks in use and checks for new ones (see [docs/UPDATES.md](docs/UPDATES.md)).
- **Rules and settings:** the Rules button explains everything the sim automates and has the Full control setting.
- **Cards everywhere:** legends, gear and battlefields are drawn as their cards, and the Recent feed and the Log show a thumbnail of the card each line is about. Hover any of them to read it in the side panel: name, cost, Might and rules text at a size you can read, keywords highlighted, plus what a unit is doing right now (its current Might, damage, exhausted or stunned, gear on it). Click a **Trash** or **Banished** pile (left of each base) to look through either player's cards.
![A choice: the asking card on the left, the options as cards](docs/screenshots/choice.png)

- **Choices:** whenever the game asks you something (a target, a unit, a card, a battlefield, yes or no, one of several modes), the pop-up shows the card that's asking on the left and your options as real cards. Point at an option to read it.
- **Help on hover:** explanations live in tooltips now. Rest the pointer on a label or button to see one.

## Test it

```bash
cargo test --release                              # 166 engine tests (rules, free-for-all and 2v2, deck codes, import, AI and its guesses, theorycraft, matches, replays, goldfish, collection, meta, top decks) + 70 app tests
cargo run --release --example sim -- 500 # 500 AI-vs-AI games; fails if any game stalls
```

Every push runs the same checks on GitHub ([.github/workflows/ci.yml](.github/workflows/ci.yml)): `cargo fmt --check`, `cargo clippy --all-targets -D warnings` and the whole test suite. Formatting follows `rustfmt.toml`; the four clippy lints turned off on purpose are listed, with reasons, in the root `Cargo.toml`.

## Layout

```
crates/engine     rb_engine: rules engine, cards, decks, AI
  data/cards.json card snapshot: every card and printing, errata applied
  src/game.rs     state, actions, chain, triggers, showdowns, combat, turn steps
  src/cards.rs    card definitions (built from the snapshot) and the starter decklists
  src/script.rs   the card scripting language; src/effects.rs runs it
  src/scripts/    one r.add("Card Name", …) per scripted card
  src/catalog.rs  card snapshot lookups (by code or name)
  src/deckcode.rs Piltover Archive deck codes (encode/decode)
  src/decks.rs    deck import/export and CR 103 validation
  src/ai.rs       heuristic AI and combat forecast
  src/replay.rs   game recording and replays (decks + seed + inputs)
  src/goldfish.rs goldfish games and the speed test
  src/collection.rs collection exports and what a deck is missing
  src/meta.rs     the meta decks, updates, and the shuffled cycle
  src/top.rs      the top deck for every legend (decks/top/manifest.json), re-pull picks
  examples/       sim.rs (AI-vs-AI runner), coverage.rs (scripting progress)
  tests/rules.rs  rule-by-rule tests (Core Rules numbers in the names)
  tests/multi.rs  free-for-all and 2v2: setup, turns, teams, scoring, conceding, many AI games
crates/desktop    riftbound: the egui/eframe desktop app
  src/app.rs      the app's state, input, AI pacing and effects
  src/app/board.rs     the desktop game screen: the table, hands, side rail
  src/app/phone_board.rs  the phone's game screen, upright and sideways
  src/app/tests.rs     the app driven through its own frames: whole games, every screen, random input
  src/motion.rs   cards and units travel between zones instead of jumping
  src/app/shell.rs     the section bar, page headers, empty states (the client shell)
  src/app/decks_ui.rs  the Play screen and deck library
  src/app/builder_ui.rs  deck builder
  src/app/replay_ui.rs   replay list and viewer
  src/app/mp_ui.rs       playing a friend: lobby, move routing, resync, chat
  src/app/stats_ui.rs    the stats page (src/stats.rs keeps the results log)
  src/app/goldfish_ui.rs goldfish games and the speed test
  src/app/collection_ui.rs  your collection: paste box, missing cards and cost
  src/app/meta_ui.rs     meta updates from web tournament lists: preview, approve, revert
  src/app/top_ui.rs      top decks re-pull: preview, approve, revert
  src/app/table_ui.rs    free-for-all and 2v2 tables: setup, starting, the AI seats
  src/app/party_ui.rs    online tables: seats for friends, move routing, resync
  src/app/prompt_ui.rs   every choice as one pop-up: the asking card, the options as cards
  src/sound.rs    sound effects (shipped recordings; your files replace them)
  src/link.rs     the connection to a friend (iroh): codes, host/join, reconnect, table hosting
  src/replays.rs  saved replays (last 50 + starred)
  src/prices.rs   card prices (TCGCSV mirror of TCGplayer)
  src/webdecks.rs   decks from the web: Piltover Archive, riftdecks.com, the source test, pasted links
  src/topdecks.rs   Riot's Top Decks articles for the top decks re-pull
  src/library.rs  saved decks
  src/draw.rs     hand-drawn cards, units, glows, emblems, buttons, the card reader
  assets/fonts    Fraunces, Barlow, Barlow Semi Condensed, an Inter Tight symbol subset (SIL OFL)
  assets/sounds   card-table foley (Kenney, CC0)
tools/            build_cards.py (rebuilds the card snapshot), build_sounds.sh (rebuilds the sounds)
docs/             rules audit, scripting progress, sources, screenshots
```

## Rules sources

The Core Rules (updated Oct 9, 2026) and errata come from the official Rules Hub: https://playriftbound.com/en-us/rules-hub/
Card data comes from the official Card Gallery, via https://github.com/LouisCourrian/riftbound-cards. Deck codes follow Piltover Archive's format (https://www.npmjs.com/package/@piltoverarchive/riftbound-deck-codes, Apache-2.0).

This is an unofficial fan project, not affiliated with Riot Games.
