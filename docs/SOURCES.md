# Sources

- Rules Hub (current Core Rules, Tournament Rules, patch notes, errata): https://playriftbound.com/en-us/rules-hub/
- Core Rules PDF, updated Oct 9, 2026: https://cmsassets.rgpub.io/sanity/files/dsfx7636/news_live/5c7946f7c3b8c6e0faff85ab6dadc6d2e721ea94.pdf
- Origins card errata: https://playriftbound.com/en-us/news/rules-and-releases/riftbound-origins-card-errata/
- Spiritforged errata: https://playriftbound.com/en-us/news/rules-and-releases/riftbound-spiritforged-errata/
- Unleashed errata: https://playriftbound.com/en-us/news/rules-and-releases/unleashed-errata-updates/
- Vendetta errata: https://playriftbound.com/en-us/news/announcements/vendetta-errata-updates
- Radiance errata: https://playriftbound.com/en-us/news/announcements/radiance-errata-updates
- Card data snapshot (`crates/engine/data/cards.json`, scraped 2026-11-14): `cards.json` release asset of https://github.com/LouisCourrian/riftbound-cards, a scrape of the official Card Gallery (https://playriftbound.com/en-us/card-gallery/) with the official errata merged in. Rebuilt with `tools/build_cards.py`. Known scrape error, fixed in the builder: 30 Radiance cards numbered RAD-001 to RAD-138 have a wrong or empty domain (e.g. Bilgewater Tracker as Body, The Good Stuff as Body). Radiance numbers its single-domain cards in blocks of 23 (Fury, Calm, Mind, Body, Chaos, Order) and every other card in that range fits, so the builder takes the domain from the number. Rune printings from SFD and UNL (e.g. `SFD-R05a`) aren't in the gallery; the deck-code reader maps R01 to R06 to the six basic runes.
- Cross-check for card text: Riftcodex, https://riftcodex.com (API: https://api.riftcodex.com/cards?set_id=ogn). Radiance isn't in Riftcodex yet.
- Deck code format: `@piltoverarchive/riftbound-deck-codes` 1.5.0 (Apache-2.0), https://www.npmjs.com/package/@piltoverarchive/riftbound-deck-codes
- Text list, TTS and Pixelborn formats (with examples): https://alan-cha.github.io/silhouette-card-maker/plugins/riftbound
- Decklists for the Origins champion decks: https://www.breakflip.com/actualites/3163.html
- Riot developer policy for Riftbound apps: https://developer.riotgames.com/docs/riftbound
- Card images: official Card Gallery scans on Riot's CDN (`cmsassets.rgpub.io`), URLs from the snapshot. Fetched and cached locally by the app at runtime; not bundled.
- Standard ban list (`crates/engine/src/bans.rs`): Riot's ban announcements of Mar 31, Jul 24, Sep 18 and Nov 23, 2026 (Rules Hub, "Rules and releases" news). Piltover Archive marks the same cards BANNED.
- Meta cycle ranking: riftbound.gg, "Radiance Post-Ban Meta Tier List Prediction & New Decklists to Try", https://riftbound.gg/radiance-post-ban-prediction-tier-list/
- Meta cycle decklists: Piltover Archive deck pages (https://piltoverarchive.com/decks), one per legend; links and authors in `decks/meta/manifest.json` and `docs/META.md`.
- Display font: Cinzel (SIL OFL 1.1), static 700/900 instances from the Fontsource npm package @fontsource/cinzel 5.3.0, converted WOFF to TTF.
