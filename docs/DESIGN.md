# Design

The app's look, worked through the design method the user supplied
(subject first, one accent with one job, separate display and reading type, one light, measured contrast).
Tokens live at the top of `crates/desktop/src/draw.rs`; change them there, not inline.

## Art direction: a Riot digital game (Dec 26, 2026)
Asked for: "feel more like a game instead of a sim", like an actual game of Riftbound, with extra animations
for certain cards. The direction picked was a Riot digital card game (Legends of Runeterra's dramatic board and
big effects), with the table look kept underneath. Desktop and phone get the same treatment.
- **The board is an arena** (`cine::arena`). The cloth stays, but each battlefield's art is washed wide behind
  its half of the board, drifting slowly, with soft seams between them, a warm light from above and dark edges.
  Every game's table looks like the places it's fought over.
- **Battlefield zones are framed** (`draw::zone_frame`): an outline in the holder's colour, a thin gold inner line,
  gilded corner brackets. A battlefield with a showdown on it lights up from inside.
- **Big things get a moment** (`app/cine.rs`). The engine reports a card resolving (`FxKind::Resolve`), an
  ability being used (`Activate`) and where a point came from (`Score { bf }`, `Conquer { bf }`); the app turns
  each batch into a short sequence:
  - a **champion** played comes in as its card, large, over a dimmed board, with turning rays, its name and
    "YOUR / THEIR CHAMPION", then flies to its place and lands with its own burst (about 1 s);
  - a **big spell** (cost 5+, removal, counters, team pumps, 4+ damage, or one of the named signatures) shows its
    card in the middle; then its effect leaves the card in its own look: Falling Star is a meteor, Super Mega
    Death Rocket! a rocket, Disintegrate and Hextech Ray beams, Sky Splitter and the other sky spells lightning
    from above, rain spells several hits, The Ruination a nova. Smaller spells skip the card and just travel;
  - a **legend** flares (its portrait lifts and glows) and its effect reaches what it hit;
  - **combat** clashes at its battlefield with "COMBAT"; a **conquest** sends a shockwave, a column of light
    and "CONQUERED"; points fly to the score ring.
  Champions have a look each (`CHAMPS`, about 100: Jinx pink and cyan rockets, Volibear storm, Ahri foxfire);
  anything else takes its domain's.
- **Hits wait for the effect.** Damage numbers, the hit jolt and the death all wait until the missile lands
  (`cine_fx` returns each one's delay), and the AI and your automatic passes wait for a sequence to finish
  (`Cine::busy_until`, never more than 3.2 s). A choice that comes right after (Jinx's "discard 2") waits for
  the entrance too (`holds_prompt`). With a friend nothing waits: their moves come when they come.
- **The effects** are one particle and light system (`vfx.rs`), drawn as a single mesh per frame: 18 looks
  (storm, flame, blast, arcane, void, blades, wind, bloom, frost, radiance, shadow, shots, quake, tide, sand,
  song, cards, hextech), shots that fly (orb, streak, rocket, meteor, spinner), rings, lightning, beams, columns,
  rays, cuts, flashes and screen shake. Glow is additive (a colour with alpha 0 in egui's premultiplied blend).
  Motes drift over the board in the battlefields' colours.
- **Effects: Full / Light** in the game's Rules panel (saved with the sound settings). Light keeps the travelling
  effects but skips the entrances and the big cards, shakes nothing, uses fewer particles and drifts nothing:
  for slower machines and for people who'd rather play fast.

## Move grades (Dec 30, 2026)
A badge is a sign on a colour (`review_ui::badge_of`), and every sign differs, so colour is never the only cue. It sits
on the step in the replay panel, on the corner of the card that acted, on the graph as a dot and in the recap's Moves tab.
Text beside it is one label, what it cost, and one "Better: ..." line; what a label means is in its tip.

## Art direction: at the table (Dec 17, 2026)
The game is played on a table, so every screen sits on one. The previous direction copied the League
client (navy ground, hextech gold frames, corner filigree, Inter everywhere) and read as a generic
"dark fantasy app"; two people who build games for a living said it felt AI-made. What changed, and why:
- **Ground:** a dark slate cloth (`mat()` in draw.rs: a tiling woven texture made once in code, a warm lamp
  over the middle, darker edges). Menus use the same cloth a shade darker (`background()`). Slate, not navy:
  `BG0` is #090A0B and the old navy fills were moved to neutral slate of the same lightness.
- **Zones are printed, not boxed.** Bases are faint ink outlines on the mat (`printed_zone()`), with no labels:
  position says whose they are. Deck, trash and banished cards are piles (`pile()`) with their counts.
- **Battlefields are the art.** Each battlefield's card art fills its zone (`arena_uv()` crops above the text
  box), shaded where units stand; the name and rules sit on a plate in the middle. Whoever holds it lights the
  edge in their colour and gets a "Yours"/"Theirs" tab.
- **Runes are cards** (`rune_card()`): upright when ready, turned sideways when spent, like the real thing.
  Exhausted units turn sideways too, and take a wider slot so nothing overlaps.
- **Score is a ring** around a number (`score_gem()`), the same on desktop and phone.
- **Buttons** use the game style everywhere (bevel, lip, press). Gold stays as the metal for rims; Riftbound
  orange stays the one accent for the next action.
- **Less text.** A board shows state with objects; sentences like "3/5 runes · 4 in hand · deck 35" are gone.
  The Play screen no longer narrates what Play will do, and decks only show a status when something is wrong.

## Motion
Nothing on the board jumps. `motion.rs` keeps where each card and unit was last drawn, keyed by uid (a card
keeps its uid from hand to board), and eases it to where it belongs now: a played unit flies from the hand to
its row, a drawn card comes off the deck, rows close up when something leaves, an exhausted unit turns over
0.24 s. Long trips arc and lift a little. Hit-testing always uses the target rect, so input never waits.
Effects on top: a hit shakes and flashes the unit (`jolt()`), a dead unit burns away with embers
(`burn_away()`), and a point flies from the battlefield to the scorer's ring (`spark()`).

## Sound
Real card-table foley from Kenney's CC0 packs (Casino Audio, Impact Sounds, Interface Sounds, RPG Audio,
Music Jingles), built by `tools/build_sounds.sh` into `assets/sounds/` and embedded. Most sounds have several
takes played in turn (never the same take twice in a row). A file in the data folder's `sounds/` replaces a
sound; the old synthesized versions remain as the fallback if a take won't decode.

## Type
- **Display:** Fraunces, soft and heavy (`display()`, `title()`, and numbers on game pieces): a static
  instance cut from the variable font with fontTools (opsz 48, wght 800, SOFT 100, WONK 0).
- **Reading:** Barlow Medium (`body()`) and Bold (`bold()`, `figure()`).
- **Labels and buttons:** Barlow Semi Condensed Bold (`ui_font()`, `label()`).
- **Symbols:** arrows, check marks and a star come from a 3 KB subset of Inter Tight, the first fallback.
- All under the SIL OFL (`assets/fonts/OFL-*.txt`). Paragraphs that would end on a lone word are set with
  `balanced()`.

## Previous direction (Nov 29 to Dec 16): the League client shell
Kept for the record; superseded above. The outer structure borrowed the League client's hextech
skeuomorphism (gold-framed panels, corner pieces, a medallion, a faint hex lattice) around flat, square-cut
content; navy ground (#010A13), Inter Tight display type and Inter for reading.

## Screens
- **Play (the old main menu):** the matchup is the subject. Each side shows its legend and chosen champion at the largest size
  the window allows, with the legend name, domains, status and deck underneath. Setup is one strip
  (Opponent: fixed deck / meta cycle · AI difficulty · who goes first · format), then one line saying what Play
  will do and the orange Play button. The other sections moved to the bar, so the row of seven equal buttons is gone.
  Notices (toasts) now show on the menu and library too; before, they were only drawn in a game, so
  messages like "meta cycle is locked" never appeared.
- **Deck library:** your decks, then starters, then the 20 meta decks, each under a label. At narrow widths the
  deck header stacks under its cards and the action buttons wrap.
- **Board:** game events moved out of the middle of the battlefields into a "Recent" feed in the right rail,
  above the main button. Battlefields are square gold-framed panels with corner pieces, a teal (yours) or coral (theirs) edge when controlled, and Inter Tight names; zones are labelled quietly.

## Checked at
1480 x 920 and the minimum window, 1120 x 740 (`docs/screenshots`). Captures: `Xvfb` + `import`
(see CLAUDE.md); `RB_NO_ART=1`, since this workspace can't fetch the card scans.

## Contrast
`python3 -I tools/contrast.py` computes WCAG 2 ratios and APCA Lc (APCA-W3 0.0.98G-4g constants) from the
token values, compositing alpha the way egui paints it. Targets: body text WCAG 4.5:1 and Lc 75; content
text and UI labels 4.5:1 and Lc 60; display type 3:1 and Lc 45; deliberately muted text (disabled buttons,
legends already met this round) Lc 30, as spot reading. The two instruments are reported separately; an APCA
pass is not a WCAG 2 conformance claim.

```
pairing                                                       px   WCAG2  APCA Lc  need          result
Body text (TXT) on page ground                                13   16.18     94.6  4.5:1 / Lc75   pass
Body text on panel (lightest point)                           13   12.43     91.5  4.5:1 / Lc75   pass
Secondary text (DIM) on page ground                           12   10.38     67.2  4.5:1 / Lc60   pass
Secondary text (DIM) on panel top                             12    7.98     64.1  4.5:1 / Lc60   pass
Secondary text (DIM) on setup strip                           12    7.98     64.1  4.5:1 / Lc60   pass
Recent-feed text on feed row                                  13   13.84     92.9  4.5:1 / Lc75   pass
Display headings GOLD2 on ground                              28   13.87     84.3  3.0:1 / Lc45   pass
Deck name GOLD2 on panel                                      28   10.66     81.2  3.0:1 / Lc45   pass
Button label TXT on slate (top)                               15   10.44     88.7  4.5:1 / Lc60   pass
Selected label GOLD2 on selected (top)                        15    7.76     75.6  4.5:1 / Lc60   pass
Accent label on orange (top, lightest)                        16   11.31     70.6  4.5:1 / Lc60   pass
Accent label on orange (bottom, darkest)                      16    9.13     60.4  4.5:1 / Lc60   pass
Disabled label (DIM 75%) on disabled                          15    5.07     43.5      — / Lc30   pass
YOU label (ME) on panel                                       11    8.30     66.6  4.5:1 / Lc60   pass
OPPONENT label (OPP) on panel                                 11    7.54     61.3  4.5:1 / Lc60   pass
PLAYABLE label (OK) on panel                                10.5    9.76     68.0  4.5:1 / Lc60   pass
TO SCRIPT label (WARN) on panel                             10.5   10.57     72.4  4.5:1 / Lc60   pass
Zone label (ME 75% + TXT) on zone                             10   10.02     72.9  4.5:1 / Lc60   pass
Zone label (OPP 75% + TXT) on zone                            10    9.38     69.1  4.5:1 / Lc60   pass
Group label DIM on rail                                       10    9.43     66.2  4.5:1 / Lc60   pass
Chain label GOLD2 on rail                                     10   12.59     83.3  4.5:1 / Lc60   pass
Card rules text on rules box (darkest box over BG0)           10   15.41     90.1  4.5:1 / Lc75   pass
Meta chip text on chip                                       9.5    6.46     67.4  4.5:1 / Lc60   pass
Met-this-round legend (dimmed on purpose)                   13.5    4.70     39.6      — / Lc30   pass
Warn line on ground                                           13   11.53     73.2  4.5:1 / Lc60   pass

failing: none
```

Spot checks on rendered pixels (taken from the screenshots, most common pixel vs. the most distant one):
Play vs AI label 9.86:1 / Lc 64.0 · Deck Library label 11.47:1 / Lc 90.3 · setup sub-text 9.33:1 / Lc 66.1 ·
selected option 8.84:1 / Lc 78.2 · opponent tag 8.72:1 / Lc 63.2 · Recent feed 13.99:1 / Lc 93.0 ·
zone label 10.18:1 / Lc 70.1 · library group label 7.98:1 / Lc 64.1.

### Not measured yet
- Text on the hand-drawn card faces at their smallest scale (type line, rules text under 8 px on board units
  and in the deck grid). These sit on domain-coloured gradients that vary per card; the rules box is dark
  enough everywhere (measured on the darkest case above), the type line over light domains (Order, Body) is not.
- Anything over real card scans, which this workspace can't download.
- Colour-vision: player identity also uses position and text tags, domains also use names; not tested with a
  simulator.

## The client shell (Dec 13, 2026)
The menus were reworked as one client, following *Universal Principles of Design* (Lidwell, Holden, Butler).
The process was the book's: an audit of every menu screen against the principles, a short list of rules,
the shared pieces built once (`app/shell.rs`, the button styles in `draw.rs`), every screen moved onto them,
then each screen checked at 1480 x 920 and 1120 x 740.

What the audit found, and the rule each finding became:
- **Wayfinding, consistency.** Every screen was an island with its own Back button. Now a section bar sits on
  every menu screen (`draw_nav`): Play, Decks, Sealed League, Theorycraft, Replays, Stats, Play a Friend, in a
  fixed order, the current one lit with a gold underline. Screens inside a section name their parent before
  the title ("Deck Library ›"), which is also the way back (Esc too). A game, a replay, a match's setup and
  a connected friend's lobby keep the whole window, with their own Leave/Back.
- **Hick's law, hierarchy.** The menu ended in seven equal buttons; the deck library had eight equal actions
  and four more in its header. Now the bar carries navigation, each screen has one orange button, and the
  rest is graded secondary / text buttons. Deck actions are grouped by proximity: use it (for you, for the AI),
  edit, then the copies as quiet text buttons kept together when the row wraps.
- **Signal-to-noise, highlighting.** Capitals on every button and gold corner trim on every panel. Now button
  labels are Title Case (spaced capitals stay for the small section labels, where they work as labels), and
  the corner trim (`frame()`) is kept for the hero panels only: the matchup on Play, the new-run card in the
  league. Everything else is the plain `panel()`.
- **Alignment, grid.** Headers, tabs and panels didn't share edges. Now pages use one outer margin (24) and
  one gutter (16) (`MARGIN`, `GUTTER`), the page title sits on the content's left edge, and page actions sit
  on the title row's right, centred on it. The header row is 64 px, 52 px in a short window.
- **Entry points.** Stats, Replays and Play a Friend opened on big empty frames. Empty pages now say what will
  appear there and offer the way to fill it (`empty_state`: "Go to Play"), filters only show once there's
  something to filter, and Play a Friend explains the three steps of a game with a friend under Host and Join.
- **Mapping, constraints.** Option sets (difficulty, format, filters, tuning time) are chips that show the
  choice in place; tabs inside a page (Theorycraft's steps) are text tabs on a hairline (`page_tabs`).

The in-game board wasn't part of this pass. Its buttons use the same `button_look`, so they pick up the Title
Case labels and the new rims, but the board's layout is unchanged.

## iPhone (Dec 13, 2026)

Designed around a 6.1–6.3 inch iPhone (393×852 and 402×874 points), checked down to 375×667 and up to 440×956, upright and sideways.

- **Same parts, one column.** Each screen keeps its desktop content and buttons, re-laid in one column upright or two sideways. Nothing is phone-only except the shell: the tab bar (upright) or rail (sideways), the page header with a back chevron, and the one pinned action at the foot of a page (the orange button sits where the thumb is).
- **Sections.** Upright, five tabs: Decks, Puzzles, Play (raised, in the middle), League and More (Replays, Theorycraft, Stats, Play a Friend, sound, card art). Sideways, all eight in a rail with sound at its foot. The live dots (today's puzzle, a league run, a Theorycraft run) are the same as on the bar.
- **Touch targets** are at least 34 points tall (most are 40–46), and a tap that misses lands on the nearest target within 12 points. The volume control is the desktop's five bars, spread 20 points apart so each is its own target, next to a 40-point mute. `layout_audit` checks every screen for targets that overlap, are under 30 points or leave the safe area. Hover can't exist, so everything hover did has a tap or a hold: a long press reads a card, the − on a card takes a copy out (the desktop's right-click), and help that lived in tips is written out where it matters (table rules, how the meta ranks).
- **Fingers on the board (Dec 18, 2026; `app/touch.rs`).** A finger does one thing per touch, decided as it goes: a quick still tap is a click (select, target, choose, the tray's buttons); held still for 0.35 s it reads the card under it, large, on the other half of the screen, and sliding then reads others; on your hand the reader shows at once (after 0.12 s, so a tap doesn't flash it) and sliding along the hand reads each card. Lifting after a read does nothing: holding a card can never play it. Pulling a card up out of the hand picks it up: it rides above the finger, the places it can go glow, the one under the finger lights up, and a pill says what letting go does ("Play here", "Choose this", "Drop on a target"). Let go on the board to play it (on its target, battlefield or base; a card with no choices plays wherever it's dropped), back in the hand to put it away. A targeted card that misses stays up for a tap on a target; one with an extra cost (a discard) stays up for that. Your ready units drag to where they should move. Abilities are buttons beside the unit, gear or legend they belong to, not in the tray (one you can't use says why when tapped). A mouse is unchanged.
- **Safe areas.** Content stays inside the notch or Dynamic Island and the home bar (egui's safe-area insets on iOS, `RB_SAFE` on desktop).
- **The board.** Upright: the opponent's strip on top, battlefields stacked in the middle, your base, your bar with the main button, and the hand fanned at the bottom; the log, rules, chat and Concede in a drawer behind ☰. Sideways: battlefields side by side, with a control column on the right. Prompts fill the screen with their buttons in one row at the bottom.
- **Text.** Body stays at 12–14.5 points; page titles 20–21; the big numbers (record, win rate) 40.

## iPhone as a game (Dec 16, 2026)

The phone dropped the desktop client's look for a mobile card game's, taking cues from Hearthstone, MTG Arena and Pokémon TCG Live while keeping Riftbound's navy and gold, pushed warmer. The desktop is unchanged: everything here is behind `draw::set_game_style`, which is on only when the window is phone-shaped, so the same `button_look`, `panel`, `row_box`, `tile`, `field` and `badge` calls draw either look.

- **Pieces.** Buttons are chunky and beveled, sitting on a darker lip they sink into when pressed (the press shows under the finger, before the tap lands). Panels, rows and tiles are rounded with a gradient and a gold edge. Round gold-rimmed **medallions** carry icons, the back button and the board's ☰. Empty card slots are dashed.
- **Ground.** A deep navy with a warm pool of light at the top, and new screens fade in over about a quarter second instead of cutting.
- **Shell.** Upright, the tab bar is Decks, Puzzles, **Play**, League, More, with Play raised in the middle as a gold medallion (the lobby button). Sideways, the same medallion heads the rail. Page titles are a display face over a fading gold rule with a diamond; More is a sheet from the bottom with tiles.
- **Home (Play).** The matchup as two big legend cards facing off over a VS medallion, each with a name plate; tap a card to change that deck. The four match settings (opponent, AI, who goes first, format) are chips; each opens a picker sheet with every choice described. A big glowing Play button, then tiles into today's puzzle (its difficulty and goal, or "Solved today") and the Sealed League (the run's record). The top bar carries the wordmark, the puzzle streak (a flame) and a league run's record. Sideways: the matchup on the left, the rest on the right.
- **The board.** A playmat with a faint rune circle under the battlefields. The opponent's bar: portrait, name, icon counts (hand, ready/total runes, deck), and a score gem: the points in a gold-rimmed disc inside a ring of one segment per point needed. Your bar: portrait, score gem, runes, counts (or what you're waiting on, when it's not your turn), and the main button. Battlefields are framed with gold corner brackets and a pill across the middle with the name and who holds it; bases are lanes tinted by owner. The hand is about a fifth bigger upright; sideways the cards peek up from the bottom edge, bigger, and the one you touch rises all the way. "YOUR TURN" springs in as a gold-ruled band. Upright, the hint line moved into your bar so it never covers a unit.
- **Decks.** The library is a grid of deck boxes (two across upright, three or four sideways): the legend's art across the top (the domains' colours and the champion's name until art is on), the domain gems and YOU / AI / meta rank on the art, and a plate with the name, the legend and whether it plays. The builder has a deck bar along the foot: a ring filling toward 40 cards, the energy curve, and a button over to the deck.
- **Haptics.** A light tap on buttons, a medium one when a card is played, a heavy one for combat, conquering and deaths, a selection tick on your turn and on rare reveals, a success buzz for a win and a warning buzz for a loss or an error. They follow the sound effects, so they come with the same events, and they still play when the sound is muted.

## XP (Dec 17, 2026)

XP gets its own colour, a jungle jade (96, 214, 160), so it never reads as points (gold), your side (teal-blue) or a warning. Its mark is a small hexagon, filled when there's some XP. On desktop it's a pill after the player's name ("2 XP"); on the phone it's the second count in a HUD row (hand, XP, runes, deck), placed where it can't be squeezed out. It only appears for a player whose cards use XP (or who has some), so other decks see no new clutter. Abilities that spend XP end their button label with the cost ("Buff me · 2 XP"). The Updates panel uses the standard panel and buttons.

## Puzzles (Dec 13, 2026)

- **Its own section,** second on the bar after Play, because it's something you come back to each day. A gold dot means today's puzzle is waiting.
- **The page** answers "what's today's, and how am I doing?" first: today's card (level, goal, the opponent, Play) on the left, then the streak tiles, then Endless. The calendar sits below with the week's schedule beside it, so the weekday pattern (easy at the start of the week, harder at the end) can be learned at a glance. Marks on the calendar are shapes as well as colours: a tick (solved), an eye (solution shown), a dot (tried), so they read without colour.
- **In a puzzle** the board is the normal one, so nothing has to be relearned. The goal gets its own strip above the battlefields instead of floating over them (an early version covered the units). Restart and Show Solution sit in the strip, away from End Turn. On a sideways phone the strip goes in the control column. Their hand, when it's face up, is a button that opens it over the board.
- **Results** are a card over the board in the usual game-over style: Solved (with the tries), Not This Time (Try Again, Show Solution) and That's the Line after a shown solution. Wording says what happened and what's next, never blame.
- **Show Solution** plays the line one step every 0.8 s with "step k of n" in the strip and Stop beside it, so you can follow it instead of reading a list of moves.
- **Difficulty** is one word (Easy, Medium, Hard) with the same three colours everywhere: the day card, the calendar legend, Endless and the in-game strip.

