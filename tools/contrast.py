# WCAG 2 contrast and APCA (APCA-W3 0.0.98G-4g constants) for the app's rendered pairings.
# Colours are composited the way egui paints them (alpha over the surface below).
def lin(c):
    c = c / 255
    return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
def lum(rgb): r, g, b = (lin(x) for x in rgb); return 0.2126*r + 0.7152*g + 0.0722*b
def wcag(fg, bg):
    a, b = sorted([lum(fg), lum(bg)], reverse=True); return (a + 0.05) / (b + 0.05)
def apca(txt, bg):
    def y(rgb): r, g, b = ((x/255) ** 2.4 for x in rgb); return 0.2126729*r + 0.7151522*g + 0.0721750*b
    def clamp(v): return v if v > 0.022 else v + (0.022 - v) ** 1.414
    yt, yb = clamp(y(txt)), clamp(y(bg))
    if abs(yb - yt) < 0.0005: return 0.0
    if yb > yt:  # dark text on light
        s = (yb ** 0.56 - yt ** 0.57) * 1.14
        return 0 if s < 0.1 else (s - 0.027) * 100
    s = (yb ** 0.65 - yt ** 0.62) * 1.14
    return 0 if s > -0.1 else (s + 0.027) * 100
def over(fg, a, bg): return tuple(round(f*a + b*(1-a)) for f, b in zip(fg, bg))
def mix(a, b, t): return tuple(round(x + (y - x) * t) for x, y in zip(a, b))

BG0=(1,10,19); BG1=(9,20,40); TXT=(240,230,210); DIM=(196,190,174); GOLD=(200,170,110); GOLD2=(240,222,178)
ME=(10,200,185); OPP=(255,152,158); OK=(112,214,128); WARN=(246,192,82); ACC_T=(255,150,50); ACC_B=(255,150,50); ON_ACC=(12,4,0)
PANEL_T=(12,22,34); PANEL_B=(4,12,21); SLATE_T=(20,26,32); SLATE_B=(20,26,32); SEL_T=(30,35,40); SEL_B=(30,35,40)
DIS_T=mix(SLATE_T, BG0, .4); DIS_B=mix(SLATE_B, BG0, .4); FEED=(12,20,28); RAIL=(5,13,22)
BG_TOP=(6,20,34)
ZONE = over((18,44,50), .55, mix(BG_TOP, BG0, .4))
# required level: body = WCAG 4.5 + APCA 75 (fluent); large/bold>=14px bold-ish UI labels = WCAG 4.5 + APCA 60; display >= 24px = WCAG 3 + APCA 45; spot = APCA 30
rows = [
 ("Body text (TXT) on page ground", TXT, BG0, 13, "body"),
 ("Body text on panel (lightest point)", TXT, PANEL_T, 13, "body"),
 ("Secondary text (DIM) on page ground", DIM, BG0, 12, "content"),
 ("Secondary text (DIM) on panel top", DIM, PANEL_T, 12, "content"),
 ("Secondary text (DIM) on setup strip", DIM, PANEL_T, 12, "content"),
 ("Recent-feed text on feed row", TXT, FEED, 13, "body"),
 ("Display headings GOLD2 on ground", GOLD2, BG0, 28, "display"),
 ("Deck name GOLD2 on panel", GOLD2, PANEL_T, 28, "display"),
 ("Button label TXT on slate (top)", TXT, SLATE_T, 15, "content"),
 ("Selected label GOLD2 on selected (top)", GOLD2, SEL_T, 15, "content"),
 ("Accent label on orange (top, lightest)", ON_ACC, ACC_T, 16, "content"),
 ("Accent label on orange (bottom, darkest)", ON_ACC, ACC_B, 16, "content"),
 ("Disabled label (DIM 75%) on disabled", over(DIM, .75, DIS_T), DIS_T, 15, "spot"),
 ("YOU label (ME) on panel", ME, PANEL_T, 11, "label"),
 ("OPPONENT label (OPP) on panel", OPP, PANEL_T, 11, "label"),
 ("PLAYABLE label (OK) on panel", OK, PANEL_B, 10.5, "label"),
 ("TO SCRIPT label (WARN) on panel", WARN, PANEL_B, 10.5, "label"),
 ("Zone label (ME 75% + TXT) on zone", mix(ME, TXT, .25), ZONE, 10, "label"),
 ("Zone label (OPP 75% + TXT) on zone", mix(OPP, TXT, .25), ZONE, 10, "label"),
 ("Group label DIM on rail", DIM, RAIL, 10, "label"),
 ("Chain label GOLD2 on rail", GOLD2, RAIL, 10, "label"),
 ("Card rules text on rules box (darkest box over BG0)", (232,228,214), over((0,0,0), 120/255, mix((200,60,60), BG0, .9)), 10, "body"),
 ("Meta chip text on chip", mix(GOLD, TXT, .6), over(GOLD, .22, mix(SLATE_T, BG0, .35)), 9.5, "label"),
 ("Met-this-round legend (dimmed on purpose)", over(DIM, .7, PANEL_T), PANEL_T, 13.5, "spot"),
 ("Warn line on ground", WARN, BG0, 13, "content"),
]
need = {"body": (4.5, 75), "content": (4.5, 60), "label": (4.5, 60), "display": (3.0, 45), "spot": (None, 30)}
print(f"{'pairing':58} {'px':>5} {'WCAG2':>7} {'APCA Lc':>8}  need          result")
fails = []
for name, fg, bg, px, kind in rows:
    w = wcag(fg, bg); l = abs(apca(fg, bg)); nw, nl = need[kind]
    ok = (nw is None or w >= nw) and l >= nl
    if not ok: fails.append(name)
    print(f"{name:58} {px:>5} {w:7.2f} {l:8.1f}  {('%.1f:1' % nw) if nw else '—':>5} / Lc{nl:<3}  {'pass' if ok else 'FAIL'}")
print("\nfailing:", fails or "none")
