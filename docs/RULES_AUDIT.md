# Riftbound sim — rules audit vs Core Rules (last updated Oct 9, 2026)

This audit was done on the first (JavaScript) engine. The Rust engine in `crates/engine` was ported from the corrected version and implements every fix below. `crates/engine/tests/rules.rs` checks each one.

| # | Area | Engine v1 did | Core Rules say | Fix |
|---|------|---------------|----------------|-----|
| 1 | Playing units/gear | Put them on the chain; opponent got priority to respond | 337.2: a finalized Unit or Gear resolves immediately (no Execute step) | Units/gear resolve on play; their "when you play me" triggers go on the chain |
| 2 | Priority after a spell | Treated the cast as the caster's pass; opponent got priority first | 337.4 / 340: controller of the newest chain item gets priority; all players pass in sequence → resolve | Caster gets priority first; UI auto-passes for you (smart stop) |
| 3 | Triggered abilities | Resolved instantly, inline | 383.3: triggers are placed on the chain like activated abilities; Turn Player orders first (383.3.d.1) | Trigger queue → chain in cleanup; opponents can react |
| 4 | Focus after a chain | Always passed focus | 346: focus passes when the chain closes, unless the chain was started by a triggered ability | Track who started the chain |
| 5 | Showdowns/combat start | Opened directly inside the move | 190.3, 344, 323 steps 6-10: moving onto a battlefield you don't control applies Contested; the showdown/combat begins in a cleanup during a Neutral Open state (after move triggers resolve) | Contested status + staging in cleanup |
| 6 | Battlefield control | Silently gave control to a lone player | 190.4: control only established at the end of a showdown/combat; lost in an Open-state cleanup when you have no units there (323.5) | Removed silent control |
| 7 | Activated abilities (Viktor legend, Orb, Vi) | Usable in showdowns | 381: abilities without Action/Reaction only on your turn, Main Phase, Open State | Main-phase only |
| 8 | Hidden cards played from facedown | Could target anything | 811: choices made while playing from facedown are restricted to that battlefield | Hidden Blade / Fight or Flight target only "here"; Sprite Call's token goes "here" |
| 9 | Unit/token location | Tokens always to base; Chompers always to base | 355.2.a: units go to your base or a battlefield you control | Location prompt for Viktor's Recruit, Sprite Call (from hand), Flame Chompers |
| 10 | Winning | Checked mid-effect | 194.2 / 323.1: checked in cleanups only | Moved to cleanup |
| 11 | Turn structure | Beginning effects resolved instantly | 315.2: start-of-Beginning effects, then Scoring Step (Hold) as a task; 317: Ending step effects, then Expiration (heal all, "this turn" expires) | Step machine that pauses for the chain |
| 12 | Combat cleanup | Healed only units at that battlefield | 468.1.a.1: "Heal all Units"; 468.1.a.2: recall attackers if defenders remain | Heal all units |
| 13 | Targon's Peak | "ready 2 runes" | Errata: "ready up to 2 runes at the end of this turn" | End-of-turn trigger |
| 14 | Mulligan recycle | In fixed order | 417.5: cards recycled together to the Main Deck go in random order | Shuffle before bottoming |

Confirmed correct already: 1v1 setup (487: random 1 of 3 battlefields each, second player channels an extra rune on first Channel, Victory Score 8), mulligan up to 2 (117), channel 2 / draw 1 (315.3-315.4), runes (164.2: exhaust → 1 Energy, recycle → 1 Power of its domain; same rune can do both), Accelerate (805), Standard Move (144: main phase, not in showdown/closed state, same destination, origins may differ, battlefield→battlefield needs Ganking), damage assignment (467.2.c lethal-in-full, Tank first), Stun (424), Final Point (473.1.b), score each battlefield once per turn (472), conquer triggers fire even when the point is replaced (383.4.c.2.c), Burn Out (432), Temporary (816), Vision = Predict (817, 437), Assault/Shield (807/814), hidden cards trashed when their owner doesn't control the battlefield (323.6.a).

Card text: re-checked every card in both decks against Riftcodex and the Origins/Spiritforged/Unleashed/Vendetta/Radiance errata pages. Only Targon's Peak has errata.

| 15 | Combat damage | Auto-assigned to kill the most units | 467.2.c: starting with the Attacker, each player assigns their damage; lethal in full before the next unit; no excess until all have lethal; Tank first | Player always assigns via a prompt (attacker, then defender); AI assigns its own |

Still simplified (by design): "you may" triggers are decided on resolution; hiding is limited to the neutral main phase.

## Deck construction (CR 103), checked on import

| Rule | What we check |
|---|---|
| 103.2 | Exactly one Champion Legend; its domains are the deck's Domain Identity |
| 103.2.b.3-5 | Every card's domains must be inside the identity; domainless (colorless/neutral) cards fit any deck |
| 103.3 | Main Deck of at least 40, counting the Chosen Champion |
| 103.3.a | Chosen Champion is a champion unit (not a Signature card) whose champion tag matches the legend's |
| 103.3.b | At most 3 copies per full name (CR 132.4), Chosen Champion included; cards that say "any number of cards named" are exempt |
| 103.3.d | At most 3 Signature cards in total, all with the legend's champion tag |
| 103.4 | Exactly 12 runes, inside the identity |
| 103.5 | 3 battlefields for 1v1, no duplicate names, inside the identity |
| 103.1 | Extra legends only when a card in the deck asks for them (Neeko, Blending In: up to 3) |
| Tournament rules | Sideboard over 8 is a warning, not an error |

Not checked: format legality and ban lists (103.3.e). A deck must be legal and fully scripted before it can be played.

## Second audit (Dec 1, 2026, Core Rules of Oct 9, 2026)

Every row has a test in `crates/engine/tests/rules2.rs`.

| # | Area | Engine did | Rules say | Fix |
|---|------|------------|-----------|-----|
| 16 | Combat result | Defenders "won" when both sides had units left | 468.3.d: both sides left, or none, is No Result | Only a side that's alone at the end wins; "win a combat" effects (Draven, Nidalee, Kha'Zix, Blossoming Dreamroot...) follow |
| 17 | Final Point | Checked only at exactly 7 points | 473.1.b: one point below the Victory Score *or higher* (a tie at 8+) | `>=` |
| 18 | Burn Out | An empty deck with an empty trash burned out once, then stopped | 432.3: each further attempt burns out again until an opponent reaches the Victory Score | Loop until an opponent can win |
| 19 | Burn N | Stopped when the deck ran out | 432.1: moving more cards than the deck holds is a Burn Out | Burn out, then finish |
| 20 | Tank + Backline | A unit with both could make every assignment illegal | 467.2.c.8: the assigning player picks which one it follows | Legal if some choice works |
| 21 | Rune pool | Not emptied at the start of the Main Phase | 316.3 / 167 | Emptied (before "start of Main Phase" effects) |
| 22 | Unique | Not checked | 825: one copy of a Unique card per deck | Deck check and builder |
| 23 | Sideboard | 8 cards; copies counted per zone | Tournament Rules 601.1.c: up to 10 Main Deck cards; 403.3: copy limits count deck and sideboard together | 10, combined limits, no runes/battlefields/legends in the sideboard |
| 24 | Repeat / Flow costs | [C] could be paid with any domain | [C] is Power of the card's domain, [A] is any | Kept apart |
| 25 | Seal Power | Pool Power from a Seal paid any domain | 164.2.b: [Add] [C] is Power of that domain | Domain-tagged pool Power |
| 26 | Deflect | Not paid for triggered choices or face-down plays | 809: opponents pay each time they choose the unit | Paid in both cases; unaffordable units aren't offered |
| 28 | Trigger order in combat | Turn player's triggers first | 466.2.d.1: in a combat, the attacker's first | Attacker first while a combat is on |
| 27 | Hidden + additional cost | Playing for [0] from face down skipped every cost | Additional costs can still be paid (Pyke, Dockside Butcher) | Offered and paid |

Card rulings changed after re-reading the printed text: Hunters' Circle and Ornn's Forge (real discounts, not refunds), Astral Heron ([2][A][A]), Raging Firebrand (next spell), Crumbling Sands (spells, not cards), Undertitan (every reveal), Riven, Deserter (any ready friendly unit pays).

## Match play (Dec 2, 2026)

| Rule | What the app does |
|---|---|
| CR 487.5: each player randomly selects one of their three battlefields | Before each game you choose (**Random pick** gives the Core Rules behaviour). The AI chooses without seeing yours. |
| TR 407.1-407.2: a designated player chooses play or draw in game 1 | The menu's *Who goes first* (Random / Me / Opponent). |
| TR 407.4: the loser of the previous game chooses | If you lost, you choose. If the AI lost, it chooses to go first. |
| TR 406.1.b: after a drawn game, same battlefields | Not needed: games against the AI always finish. |
| Best of 3, no battlefield twice (Caleb's ruling; the Tournament Rules only spell out the draw and penalty cases) | Battlefields played earlier in the match can't be picked. |
| TR 403.4 / 403.5: sideboarding 1-for-1 between games, not before game 1 | Sideboard screen between games. Copy limits are checked with the deck and sideboard counted together. The registered list comes back for the next match (403.8). Changing the Chosen Champion (403.4.a) isn't supported yet. |
