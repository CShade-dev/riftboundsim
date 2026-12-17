# Rulings and partial cards

Some card text is unclear, and some interactions aren't covered by the Core Rules. For each of
those, the engine uses the reading below. If a ruling is published that disagrees, change the
script and this file.

## Engine-wide

- **Win-combat (468.3).** You win a combat only when your units are the only ones left at that battlefield. If both sides
  still have units (the attackers are recalled) or neither does, nobody wins, so "when you win a combat" effects don't fire.
- **Trigger targets.** Targets for triggered abilities are chosen as the ability resolves, not
  when it triggers.
- **Pool Power.** Power from "[Add] [A]" (Gold, Gutter Guardian, Jhin) can be spent as any domain. A Seal's "[Add] [C]" is
  Power of the Seal's domain: it pays that domain's costs or any [A]. Kai'Sa, Daughter of the Void's spells-only Power is
  still treated as any domain.
- **Deflect (809).** Deflect is paid every time an opponent chooses the unit: when a spell or ability is played, when a
  triggered ability picks its target as it resolves, and when a card is played for [0] from face down. Units whose Deflect
  you can't pay for aren't offered.
- **Equipment keywords.** Keywords printed on Equipment are granted to the unit it's attached to.
- **Mighty.** When a keyword is granted "while I'm Mighty" (Fiora, Victorious), Mighty is checked
  without Assault and Shield. This avoids a loop where Shield depends on Mighty and Mighty depends
  on Shield.
- **Show Off.** Show Off is automatic. Where the shown card matters (The Empyrean), the engine
  uses the qualifying card in hand with the highest Power cost.
- **Damage from custom effects.** "Deal N" effects get Void Gate's bonus. Mutual damage
  (Challenge, Rampage) is treated as damage between units, so it doesn't.
- **Imperial Decree.** A unit that takes damage while the Decree is active is given lethal damage.
  So it dies in cleanup the same way it would to damage; it isn't a separate kill effect.

## Cards

| Card | Reading |
|---|---|
| Hunters' Circle | A real cost reduction for a player's first unit or gear played there on their turn. A card you could only afford with it can only go there. |
| Ornn's Forge | A real cost reduction for the first non-token gear you play each turn while you control it. |
| Astral Heron | The next card costs [2] Energy and [A][A] Power less (the Power discount comes off the card's own Power cost). |
| First Mate | Readies a friendly unit only. |
| Kharox | The unit played from the opponent's trash is controlled by Kharox's controller. Its owner doesn't change. |
| Emperor's Divide | You pick friendly units one at a time. The first pick fixes the battlefield. |
| Tornado Warrior | Only objects with an Empower ability can be empowered. They're disempowered at end of turn. |
| Vex, Apathetic | "They can't move it this turn" is tracked on the stunned unit. |
| Rek'Sai, Void Burrower | "Banish one, then play it": you pay the card's cost. |
| Shimmering Swimmer | The optional "kill a friendly unit or gear" is asked when the play trigger resolves, not as the card is cast. The outcome is the same. |
| Bilgewater Tracker | "Up to 2 units" are two different units. |
| Card Sharp | The AI opponent always declines the Gold token, because accepting gives you one too. |
| Orianna, Lady of Clockwork | The animated gear keeps its location: a deployed gear becomes a unit at that battlefield, and any other gear goes to base. When you choose another gear, the old one goes back to being only a gear in the same place. Equipment is detached first. |
| The List | The tags offered are those on the opponent's cards (deck, hand, trash, board, legend), with their legend's tag first. |
| LeBlanc, Deceiver / Mirror Image | The Reflection becomes a copy by taking on the copied card's identity. It stays a token: it isn't put in the trash or returned to hand. |
| Shady Spectacles | A unit that becomes a copy of a token stays a card. When it dies or is banished, it goes to the trash or banished pile as itself (the same principle as the Reflection above, the other way round). |
| Smoke and Mirrors, Resonating Strike | Played from face down, a choice the card's own text keeps somewhere else ("at a different location") is made freely; the other choices still come from that battlefield (811.1.d.2, 811.1.d.4). For Resonating Strike that means its battlefield is the one it was hidden at. |
| Hextech Gauntlets, Blade of the Ruined King | Equip is only offered with targets you can pay for: Gauntlets' cost depends on the chosen unit's Might, and Blade needs another friendly unit to kill. |
| LeBlanc, Everywhere at Once | A Reflection copying her also has her text. So a copy at her battlefield protects itself and the other Temporary units there. |
| Karthus, Eternal | Each Karthus you control adds one extra trigger of each Deathknell. |
| Diana, Scorn of the Moon | The Energy can only be added during a showdown. The engine doesn't track where it's spent. |
| Abandoned Hall | The player who played the spell chooses the unit. |
| Valley of Idols | The player who played the unit pays. |
| Raging Firebrand | The 5 discount applies to the next spell you play this turn, as printed. |
| Unyielding Spirit | Prevents "deal N" damage from spells and abilities. Damage from fights (Challenge, Rampage) isn't spell damage, so it isn't prevented. |
| Shakedown | The unit's controller chooses. The AI lets you draw 2 only when the 6 damage would kill its unit. |
| Twisted Fate, Gambler | Rune colours map to domains: red Fury, blue Mind, yellow Order. Other domains do nothing. |
| Jayce, Man of Progress | The free gear is played right away rather than "this turn". |
| Rek'Sai, Swarm Queen / Void Rush / Reinforce / Wild Claw | The banished card is played by paying its (reduced) cost. |
| Crumbling Sands | "Played another spell this turn": the opponent has played two or more spells this turn (the countered one counts as one of them). |
| Jinx, Rebel | Triggers once per discarded card. |
| "Excess damage" (Tryndamere, Yeti Brawler, Sivir, Vi, Trapping Grounds) | Excess is combat damage a player assigned beyond what was lethal to the units it was assigned to. |
| Bomb (token) | When it dies, its controller deals 2 to an enemy unit at its battlefield and kills their other Bombs there. |
| Orianna / Dragon Form / Lulu / Herald of the Emperor | "Base Might becomes N" replaces printed Might and permanent changes. Buffs and this-turn changes still apply. |
| The Zero Drive | A non-token unit that dies with it attached is banished with it, not trashed. The ability plays every unit banished that way. |
| Rek'Sai, Breacher | Units played by effects are accelerated automatically when you can pay for it. |
| Heimerdinger, Academy Instructor | Unit tokens under 3 Might are replaced by Mechs automatically; there's no prompt. |
| Bandle Tree / Bushwhack Trap | The second facedown card is played after the first one. |
| Jhin, Virtuoso | The spell resolves normally and is banished with Jhin afterwards, instead of being removed from the chain. |
| Neeko, Blending In | There's no deckbuilding choice. When you play her, you choose any legend to add. |
| Fallen Feline | The names offered are the spells among the opponent's cards (deck, hand, trash, banished). |
| Promising Future | A card whose Power you can't or won't pay stays banished. |
| Undying Loyalty | The Bird, Cat, Dog or Poro is chosen while paying, as an optional additional cost. |
| Chronobreak | The Power is paid as the card's domain. Tokens chosen cease to exist and don't come back. |
| Renata Glasc, Chem-Baroness | When Gold is spent by automatic payment, its extra Energy goes to your pool after the payment. |
| Demacian Standard | The +2 happens once per battlefield per turn. |
| Dockside Lock-Up | The gear's controller plays the banished unit, whoever owns it. |
| Mystic Reversal | New choices are optional, and the reversed spell can't choose Mystic Reversal. |
| Glowstone | Its controller chooses who gains it. "Your turn" is the current controller's turn. |
| Kayle, Justified | Disempowering her resets her count. |
| Dame the Despoiler | "Increase my Might" never lowers it. |
| Ivern, Friend to All | The AI opponent picks a tag its units don't have yet. |
| Brush | Units with a tag gained in play (Ivern) also get +1. |
| Star Spring | The first non-token unit played there uses up the effect, even if nothing is moved. |
| Runeblade Anvil | "Leaves the board" triggers when it dies or is killed, not when it's returned to hand. |
| Teemo, Swift Scout | A Teemo on the board is returned to hand the same way as a bounce. |
| Seraphine, Starry-Eyed Songstress | Done as an ability before the spell: exhaust her and three friendly units, and your next spell this turn costs 2 less. |
| Undertitan | "Revealed from your deck" covers every reveal effect (Rek'Sai, Void Rush, Teemo, Dazzling Aurora, Apprentice Smith, Raving Witness, Pakaa Protector, Ravenbloom Conservatory, Scrutinizing Scope, Diana, Drakehound Packmaster, and "reveal a card from among them" effects). Looking at cards isn't revealing them. |
| Pyke, Dockside Butcher | Played from face down, you may still pay the [C] additional cost. |
| Riven, Deserter | Any ready friendly unit can be exhausted to pay, including Riven or the unit being readied. |
| Irresistible Faefolk / Imposing Challenger | The AI opponent uses each of these at most 3 times a turn, so two of them can't move each other back and forth forever. |

## Partial cards

None. As of 2026-11-30 every card is fully scripted. `cargo run --release --example partials` checks this.
