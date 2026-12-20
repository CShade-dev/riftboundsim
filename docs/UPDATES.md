# Updating the iPhone app without Xcode

Two kinds of update reach the phone, and neither needs Xcode once it's set up:

| What changes | How it gets to the phone | When it's used |
|---|---|---|
| **Content**: card data (text, stats, errata, new cards' data), the puzzles, the bundled meta and top decks | The app downloads it by itself (at start, at most every 6 hours, or More › Updates › Check Now) | The next time you open the app |
| **The app**: rules, card scripts, the AI, the screens | GitHub Actions builds it on every push; SideStore offers it as an update | After you tap Update in SideStore |

iOS doesn't let an installed app swap in new compiled code, so anything in Rust needs a new build.
The difference now is that GitHub's Mac builds it, not yours, and SideStore installs it over Wi-Fi.

## One-time setup

### 1. Put the project on GitHub

Choose one:

- **A public repository (simplest, free).** GitHub Actions is free on public repositories, and the
  updates go on the repository's GitHub Pages site. Anyone could see the code and download the app.
- **A private repository, plus a public one for the updates.** The code stays private; only the
  built app and its data are public (SideStore and the app have to be able to download them). On a
  free account, private repositories get $12 of Actions a month, and a Mac minute costs $0.062:
  about 190 Mac minutes, so roughly 10–20 builds a month (a cached build takes about 8–15 minutes,
  the first one longer). Linux steps cost a tenth as much. Check usage under Settings › Billing.

Then, in Terminal, from the project folder (the one with `Cargo.toml`):

```
git init -b main
git add .
git commit -m "Riftbound"
git remote add origin https://github.com/YOUR-NAME/riftbound.git
git push -u origin main
```

**If the repository is public:** on GitHub, open the repository's Settings › Pages and set Source to
**GitHub Actions**.

**If it's private:**

1. Make a second, **public** repository, for example `riftbound-updates`, with a README (so it has a
   `main` branch).
2. Make a token that can write to it: your GitHub Settings › Developer settings › Fine-grained
   tokens › Generate new token. Repository access: only `riftbound-updates`. Permissions: Contents,
   Read and write. Copy the token.
3. In the **private** repository: Settings › Secrets and variables › Actions.
   - Secrets › New repository secret: name `UPDATES_TOKEN`, the token as the value.
   - Variables › New repository variable: name `UPDATES_REPO`, value `YOUR-NAME/riftbound-updates`.

Every push to `main` now runs **Apps** (the Actions tab shows it). The first run takes
longer (nothing is cached yet). When it's green, the source is at:

- public repository: `https://YOUR-NAME.github.io/riftbound/apps.json`
- private + updates repository: `https://raw.githubusercontent.com/YOUR-NAME/riftbound-updates/main/apps.json`

(The run also makes an `index.html` next to it with an **Add to SideStore** link and the computer
downloads below.)

### Windows and Mac

The same run builds the computer versions and attaches them to the same release as the `.ipa`:
`Riftbound-Windows.exe` (one file, everything inside) and `Riftbound-Mac.zip` (`Riftbound.app` for
Apple silicon and Intel Macs, made by `tools/build_mac.sh`). The download page links both. Neither
is signed with a paid certificate, so each asks once:

- Windows: SmartScreen says it protected your PC. Choose **More info**, then **Run anyway**.
- Mac: unzip it and open Riftbound. macOS refuses the first time; go to System Settings › Privacy &
  Security and choose **Open Anyway**.

They don't update themselves: download the newer one from the page and replace the old file. Your
decks, replays and settings live in your user folder, not next to the app, so nothing is lost. The
card data, puzzles and decks still update in the background like on the phone.

If a Windows or Mac build fails, the iPhone build is still released and the page leaves that link
out. Started by hand on another branch (Actions › Apps › Run workflow), the run only builds and
publishes nothing, which is how to try a change to the workflow before merging it.

### 2. Install SideStore on the iPhone

SideStore installs apps with your free Apple ID and re-signs them every 7 days on its own, over
Wi-Fi, so you don't plug in or rebuild each week. It needs a computer once, to install it and make a
pairing file. Follow the official install guide linked from **https://sidestore.io** (at the time of writing it uses the iloader app
on the computer and the LocalDevVPN app on the phone; keep LocalDevVPN connected when SideStore
installs, updates or refreshes).

SideStore is a community project, and iOS updates have broken it before (iOS 26.4 did, until
SideStore caught up). If that happens, the same `Riftbound.ipa` from the GitHub release installs
with any other sideloader (AltStore, Sideloadly, iloader itself): only the "update from the
source" convenience is SideStore's.

### 3. Add the Riftbound source and install

In SideStore: Sources › **+** › paste the source address from step 1 › Add. Riftbound shows up;
tap it and **Get**. From then on, SideStore shows **Update** on Riftbound after each green run.

### 4. Bring your decks over

SideStore re-signs the app under its own ID, so the copy it installs is a separate app from the one
Xcode installed, with its own data folder. Before deleting the old one:

1. Files › On My iPhone › **Riftbound** (the Xcode one): select everything (decks.json, league,
   replays, puzzles, settings…) and Copy.
2. Open the SideStore-installed Riftbound once, so its folder exists.
3. Files › On My iPhone › the new **Riftbound** folder: Paste. Then open the app.

(If both show as "Riftbound" in Files, the one with your files in it is the old one.)

A free Apple ID can have 3 sideloaded apps at a time, SideStore included. LocalDevVPN comes from
the App Store and doesn't count.

## Publishing content

Edit the data in the repository and push: `crates/engine/data/cards.json` (card data),
`crates/engine/data/puzzles.json.z` (the puzzles: `cargo run --release --example puzzles -- build …`
or `-- prune`), `decks/meta/manifest.json` and `decks/top/manifest.json`. The **Apps** run
checks the set the way the app will use it (the card data keeps every card the app knows, every
deck imports, every puzzle still wins) and refuses to publish one that fails. The version only goes
up when a file changed. Phones pick it up within 6 hours, or at once with Check Now; it's used at
the next start.

To publish by hand (or to try a set on desktop):

```
cargo run --release -p rb_engine --example content -- site/content --notes "New puzzles"
```

then put `site/content` on any web host and paste the address of its `manifest.json` in
More › Updates › Paste Address (on desktop, Updates under Play, then Ctrl+V / ⌘V).

What live content can't do: a new card's *data* arrives this way, but playing it needs its
script, which is code, so it waits for an app build. A card whose name or code disappears from the
data is refused (decks, replays and scripts find cards by those).

## How it's kept safe

- Each file in a set has its size and SHA-256 in `manifest.json`; a download is checked file by file,
  then read as the app would read it, before it replaces the set the app has. At start the set is
  checked again; one that fails is moved to `content.bad` and the built-in data is used.
- A set can ask for a minimum app version (`min_app`); an older app leaves it alone and says so.
- A set published before the app was built is ignored (the app's own data is at least as new),
  so installing a new build never brings back older downloaded data.
- More › Updates › **Use Built-in** goes back to the data that came with the app.
- Play a Friend still checks that both apps have the same card data (a different set says the
  apps are different versions), so a game can't go out of sync over it.
