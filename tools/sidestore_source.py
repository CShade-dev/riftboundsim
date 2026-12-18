#!/usr/bin/env python3
"""Write the SideStore / AltStore source for the iPhone app: a JSON file that lists the app's builds,
newest first. SideStore checks it and offers each new build as an update.

    tools/sidestore_source.py --out site/apps.json --ipa ios/build/Riftbound.ipa \
        --url https://github.com/you/repo/releases/download/build-42/Riftbound.ipa \
        --version 0.5.0 --build 42 --notes "What changed" --base https://you.github.io/repo \
        [--previous old-apps.json] [--bundle-id com.calebshade.riftboundpractice]

--previous: the source as it's published now (its older builds are kept, up to 10).
"""
import argparse, datetime, json, os, sys

p = argparse.ArgumentParser()
p.add_argument("--out", required=True)
p.add_argument("--ipa", required=True)
p.add_argument("--url", required=True, help="where the .ipa can be downloaded")
p.add_argument("--version", required=True)
p.add_argument("--build", required=True)
p.add_argument("--notes", default="")
p.add_argument("--base", required=True, help="the address the source is published at (for the icon)")
p.add_argument("--previous", default="")
p.add_argument("--bundle-id", default="com.calebshade.riftboundpractice")
p.add_argument("--owner", default="")
a = p.parse_args()

size = os.path.getsize(a.ipa)
now = datetime.datetime.now(datetime.timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")
new = {
    "version": a.version,
    "buildVersion": str(a.build),
    "date": now,
    "localizedDescription": a.notes.strip() or f"Build {a.build}",
    "downloadURL": a.url,
    "size": size,
    "minOSVersion": "16.0",
}
old = []
if a.previous and os.path.exists(a.previous):
    try:
        prev = json.load(open(a.previous))
        for app in prev.get("apps", []):
            if app.get("bundleIdentifier") == a.bundle_id:
                old = [v for v in app.get("versions", []) if str(v.get("buildVersion")) != str(a.build)]
    except (ValueError, OSError) as e:
        print(f"(the previous source didn't read, starting fresh: {e})", file=sys.stderr)

base = a.base.rstrip("/")
owner = a.owner or "you"
source = {
    "name": "Riftbound Practice",
    "identifier": f"io.github.{owner.lower()}.riftbound",
    "subtitle": "Builds of the Riftbound practice app",
    "description": "Every build of the Riftbound practice app, made by GitHub Actions from the project. Unofficial fan project, not made or endorsed by Riot Games.",
    "iconURL": f"{base}/icon.png",
    "tintColor": "#E8A33A",
    "apps": [{
        "name": "Riftbound",
        "bundleIdentifier": a.bundle_id,
        "developerName": owner,
        "subtitle": "Practice Riftbound against the AI",
        "localizedDescription": "Games against the AI at three levels, daily puzzles, the deck library and builder, Sealed League, Theorycraft, replays, stats and Play a Friend. Unofficial fan project, not made or endorsed by Riot Games.",
        "iconURL": f"{base}/icon.png",
        "tintColor": "#E8A33A",
        "category": "games",
        "versions": [new] + old[:9],
        "appPermissions": {"entitlements": [], "privacy": {}},
    }],
    "news": [],
}
os.makedirs(os.path.dirname(os.path.abspath(a.out)), exist_ok=True)
json.dump(source, open(a.out, "w"), indent=2)
print(f"{a.out}: build {a.build} ({size / 1e6:.1f} MB) and {len(old[:9])} older")
