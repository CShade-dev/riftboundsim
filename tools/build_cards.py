#!/usr/bin/env python3
"""Build crates/engine/data/cards.json from a riftbound-cards `cards.json` export.

Source: https://github.com/LouisCourrian/riftbound-cards (releases/latest/download/cards.json),
a scrape of the official Card Gallery with the official errata merged in.

Usage: python3 -I tools/build_cards.py <path/to/cards.json> [out.json]

One output record per distinct card (CR 132.4: full name + type), with every printing's
Piltover Archive style code (OGN-007, OGN-007a, OGN-302*, VEN-R01, VEN-SP1) listed.
"""
import json, re, sys, collections

SETS = ["ogn", "ogs", "arc", "sfd", "unl", "ven", "rad"]  # Piltover Archive set order
SET_RANK = {s: i for i, s in enumerate(SETS)}

def pa_code(card_code):
    """Gallery code -> (PA code, standard?) ; standard = plain main-set number."""
    m = re.match(r"^([a-z]{3})-(\d{3})([ab]?)-(\d{3})$", card_code)
    if m:
        s, n, v, tot = m.groups()
        return f"{s.upper()}-{n}{v}", (v == "" and int(n) <= int(tot))
    m = re.match(r"^([a-z]{3})-(\d{3})-star-(\d{3})$", card_code)
    if m:
        return f"{m[1].upper()}-{m[2]}*", False
    m = re.match(r"^([a-z]{3})-r(\d{2})([ab]?)$", card_code)
    if m:
        return f"{m[1].upper()}-R{m[2]}{m[3]}", m[3] == ""
    m = re.match(r"^([a-z]{3})-sp(\d+)([ab]?)-\d{3}$", card_code)
    if m:
        return f"{m[1].upper()}-SP{m[2]}{m[3]}", False
    m = re.match(r"^([a-z]{3})-t(\d{2})$", card_code)
    if m:
        return f"{m[1].upper()}-T{m[2]}", True
    raise ValueError(card_code)

CHAMPS = set()

def names(x):
    """Official card names. The gallery titles legends without the champion
    ("Daughter of the Void") and puts the champion in a signature card's subtitle."""
    name, sub = x["name"], x.get("subtitle") or ""
    tags = x.get("tags") or []
    labels = x["cardTypeLabels"]
    champ = [t for t in tags if t in CHAMPS]
    if x["cardType"] == "Legend" and champ:
        title = name if sub in ("", "Starter") else f"{name}, {sub}"
        if not title.startswith(champ[0]):
            return champ[0], title
    if "Signature" in labels and sub and sub in tags:
        return name, ""
    return name, sub

def clean(text):
    if not text:
        return ""
    t = text.replace("\r", "")
    t = re.sub(r"\n?▲\s*\n?\[OLD TEXT\].*$", "", t, flags=re.S)
    t = t.replace("’", "'").replace("[M]", "[S]")
    lines = [re.sub(r"[ \t]+", " ", l).strip() for l in t.split("\n")]
    return "\n".join(l for l in lines if l)

def main():
    src = json.load(open(sys.argv[1], encoding="utf-8"))
    out_path = sys.argv[2] if len(sys.argv) > 2 else "crates/engine/data/cards.json"
    CHAMPS.update(x["name"] for x in src if "Champion" in x["cardTypeLabels"] and x["cardType"] == "Unit")
    # The Radiance scrape has 30 cards in RAD-001..138 with a wrong or empty domain
    # (Bilgewater Tracker as Body, The Good Stuff as Body, ...). Every other card in that range
    # follows the set's 23-per-domain numbering, so the number decides the domain there.
    rad_order = ["Fury", "Calm", "Mind", "Body", "Chaos", "Order"]
    fixed = 0
    for x in src:
        m = re.match(r"(\d+)", x["cardNumber"]) if x["setCode"] == "rad" else None
        if m and 1 <= int(m.group(1)) <= 138 and x["cardType"] not in ("Legend", "Battlefield", "Rune"):
            want = rad_order[(int(m.group(1)) - 1) // 23]
            if (x.get("domains") or []) != [want]:
                x["domains"], x["domain"] = [want], want
                fixed += 1
    print(f"RAD domain fixes: {fixed}", file=sys.stderr)
    groups = collections.defaultdict(list)
    for x in src:
        x["_name"], x["_sub"] = names(x)
        full = f"{x['_name']}, {x['_sub']}" if x["_sub"] else x["_name"]
        groups[(full, x["cardType"])].append(x)
    cards = []
    for (full, ctype), xs in groups.items():
        recs = []
        for x in xs:
            code, std = pa_code(x["cardCode"])
            recs.append((x, code, std))
        # earliest standard printing gives the card's key
        def order(r):
            x, code, std = r
            return (not std, SET_RANK[x["setCode"]], code)
        recs.sort(key=order)
        key = recs[0][1]
        # rules text: errata if any, else newest standard printing (longest = keeps reminder text)
        errata = [r for r in recs if r[0]["hasErrata"]]
        if errata:
            text_src = errata[0][0]
        else:
            std = [r for r in recs if r[2]] or recs
            newest = max(SET_RANK[r[0]["setCode"]] for r in std)
            text_src = max((r for r in std if SET_RANK[r[0]["setCode"]] == newest),
                           key=lambda r: len(r[0]["abilityEffective"] or ""))[0]
        tags = list(dict.fromkeys(text_src.get("tags") or []))
        champ_name = text_src["_name"]
        if not tags or ("Champion" in text_src["cardTypeLabels"] and champ_name not in tags):
            # some gallery printings carry wrong tags (OGN Karma lists Vi): take one that names the champion
            for r in recs:
                t = r[0].get("tags") or []
                if t and (champ_name in t or not tags):
                    tags = t
                    if champ_name in t: break
        labels = text_src["cardTypeLabels"]
        base = text_src
        cards.append({
            "key": key,
            "name": base["_name"],
            "subtitle": base["_sub"],
            "full": full,
            "type": ctype if ctype != "Token" else "Token",
            "super": [l for l in labels if l != ctype],
            "domains": [d for d in (base.get("domains") or []) if d != "Colorless"],
            "energy": base["energy"],
            "power": base["power"],
            "might": base["might"],
            "tags": tags,
            "rarity": recs[0][0]["rarity"],
            "text": clean(text_src["abilityEffective"]),
            "errata": bool(errata),
            "printings": [r[1] for r in recs],
            # official card scan per printing (same order as printings); portrait 744x1039, battlefields landscape
            "images": [r[0]["imageUrl"] or "" for r in recs],
        })
    cards.sort(key=lambda c: (SET_RANK[c["key"][:3].lower()], c["key"]))
    keys = [c["key"] for c in cards]
    assert len(keys) == len(set(keys)), "duplicate keys"
    allp = [p for c in cards for p in c["printings"]]
    assert len(allp) == len(set(allp)), "duplicate printings"
    meta = {
        "source": "https://github.com/LouisCourrian/riftbound-cards (official Card Gallery scrape + errata)",
        "scraped": max(x["scrapedAt"] for x in src)[:10],
        "printings": len(src),
        "cards": len(cards),
    }
    with open(out_path, "w", encoding="utf-8") as f:
        f.write('{"meta":' + json.dumps(meta, ensure_ascii=False) + ',\n"cards":[\n')
        f.write(",\n".join(json.dumps(c, ensure_ascii=False, separators=(",", ":")) for c in cards))
        f.write("\n]}\n")
    print(meta)

if __name__ == "__main__":
    main()
