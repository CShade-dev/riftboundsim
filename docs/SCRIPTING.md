# Card scripting

Every Riftbound card is in the bundled snapshot (`crates/engine/data/cards.json`) and can be imported
in a deck. A card is **playable** once it has a script. A deck can be played once every card in it
is scripted and it passes the CR 103 deck check.

Regenerate this table with `cargo run --release --example coverage`. List a set's unscripted cards with
`cargo run --release --example coverage -- --list OGN`.

Card data: 1103 cards from 1407 printings, scraped 2026-11-14.

| Set | Cards | Scripted | Legends | Units | Spells | Gear | Battlefields |
|---|---:|---:|---:|---:|---:|---:|---:|
| OGN | 288 | 288 | 12/12 | 138/138 | 84/84 | 30/30 | 24/24 |
| OGS | 24 | 24 | 4/4 | 11/11 | 9/9 | 0/0 | 0/0 |
| SFD | 221 | 221 | 12/12 | 107/107 | 45/45 | 42/42 | 15/15 |
| UNL | 219 | 219 | 12/12 | 119/119 | 54/54 | 19/19 | 15/15 |
| VEN | 166 | 166 | 9/9 | 91/91 | 41/41 | 15/15 | 10/10 |
| RAD | 167 | 167 | 9/9 | 84/84 | 38/38 | 26/26 | 10/10 |
| **All** | **1085** | **1085** | | | | | |

(Counts leave out runes and tokens. Reprints count once, in the set where the card first appeared.)
Every card has a script, and none are partial. `cargo run --release --example partials` checks for any. Judgment calls are logged in [RULINGS.md](RULINGS.md).

## How a card is defined

A card's stats, domains, tags and printed keywords come from the snapshot. `cards::parse_kw` reads
the keywords from the rules text, including Accelerate, Assault, Shield, Tank, Ganking, Deflect,
Hidden, Backline, Ambush, Hunt, Temporary, Deathknell, Deploy, Weaponmaster, Quick-Draw, Disarm,
Equip, Empower, Flow and Repeat. A card with only keywords still needs an entry (`sc()`), so that
it's marked as checked.

Behavior lives in `crates/engine/src/scripts/`, one `r.add("Full Name", script)` per card. The
registry panics on a duplicate, and `catalog::tests::every_script_names_a_real_card` checks every
name against the snapshot.

```rust
r.add("Hextech Ray", sc().target(tg(unit().at_bf(), "Deal 3 to a unit at a battlefield", true))
    .spell(dmg(O::T(0), 3)).ai(AiKind::Dmg(3)));
r.add("Kai'Sa, Survivor", sc().on(Conquer, draw(1)));
r.add("Sett, Kingpin", sc().stat(Stat::MightFn(kingpin)));
```

The pieces, all in `script.rs`:

- **`target(tg(filter, prompt, harm))`**: a choice made as the card is played or the ability
  is activated. The filter builders are `unit()`, `gear()`, `spell()`, `spell_or_ability()`,
  `equipment()`, then `.friendly()`, `.enemy()`, `.at_bf()`, `.in_base()`, `.here()`,
  `.not_here()`, `.same_as_t0()`, `.other()`, `.tag()`, `.max()`/`.min()` (Might), `.ready()`,
  `.exhausted()`, `.token()`, `.cost_max()`, `.power_max()`, and `.when(fn)` for anything else.
  Use `Tg { optional: true, ..tg(..) }` for "up to".
- **`spell(eff)`**: what a spell does on resolution.
- **`on(When, eff)`, `on_if(When, Cond, eff)`, `tr(trig(..).once().cond(..))`**: triggered
  abilities. Self events include Play, PlayToBf, PlayFromHidden, Attack, Defend, Conquer, Hold,
  Move, MoveToBf, Die, Discarded, Exhausted, Empowered, WinCombat, Chosen and Readied. "You"
  events include YouConquer, YouHold, YouPlayAny, YouPlaySpell, YouPlayUnit, YouWinCombat,
  YouChooseFriendly, YouPlayNotFromHand, Begin, MainStart and EndTurn. Board events are
  FriendlyDies, EnemyDies, FriendlyAttacks, FriendlyDefends and OppPlaysUnit. Battlefield events
  are ConquerHere, HoldHere, AttackHere, DefendHere, PlayHere, HideHere and ShowdownHere.
- **`act`/`act_full(act(label, cost, eff).once().target(..).reaction().action().when(..).mana())`**:
  activated abilities. A cost is `cost()` plus `.e(n)`, `.p(n)`, `.a(n)`, `.t()` (exhaust),
  `.kill()`, `.recycle(n)`, `.exf()` (exhaust a friendly unit) and `.xp(n)`.
- **`stat(Stat)`**: statics. These include Might, MightFn, Grant (keyword while a condition holds),
  Aura and AuraFn (others' Might), AuraKw, Here, EnterReady, CostLess, SpellsCostLess,
  PlayToOpenBf, NoCombatDamage(Unless), Untargetable(Unless), NoPlayHere, SpellsHereCheaper,
  BonusDamageHere and BanishSelf.
- **`mods(PlayMods)`**: optional additional costs, which set `Cond::Paid`. These are Show Off,
  "spend a buff" and "kill/exhaust a friendly unit".
- **Effects (`Eff`)** include Draw, Discard, Dmg, Kill, Bounce, Stun, Ready, Exhaust, Buff, Might,
  MinusMight, Move, Recall, Token, Counter, Xp, Predict, Burn, Channel, Give, Temporary,
  Empower, Attach and Detach. Control flow uses `seq`, `may`, `iff`, `ifelse`, `each` and
  `Eff::Choose` (modes). Use `custom(fn)` for anything else; helpers are in `scripts/h.rs`.
- **`ai(AiKind)`**: tells the AI what a spell is for (Dmg, Kill, Bounce, Pump, Debuff, Draw,
  Token, Flee, Stun, Counter).
- **`partial(why)`**: the card plays, but part of its text is a no-op. Every partial card is listed
  in [RULINGS.md](RULINGS.md).

Some rules for scripts:

- **Might reductions.** Use `minus` only for "to a minimum of 1" text. A plain "-N" is
  `might(o, -N)`.
- **Choosing cards.** Choices from a zone go through `g.ask_card(p, uids, optional, prompt, extra)`.
  Pass the cards being looked at as `extra`, so the picker can show them.
- **Aura filters.** Don't put Might filters in an `Aura`: they recurse. Use `AuraFn` instead.

## Order of work

1. **Meta decks.** Done: batches `meta1`–`meta6`, in `metaplan` order.
2. **Set by set.** Done: `ogn1`–`ogn3`, `ogs`, `sfd1`–`sfd3`, `unl1`–`unl2`, `ven1`–`ven2`, `rad1`–`rad2`.
3. **Partial cards.** Done: `fix1` and `fix2` finished the last 210. New engine features get a rules
   test before the cards that use them.

## Checks after each batch

```
cargo test --release
cargo run --release --example fuzz -- 400 <seed>      # random decks from every scripted card
cargo run --release --example metasim -- 2            # all 20 meta decks, round robin
cargo run --release --example sim -- 300              # starter decks, baseline AI
```
