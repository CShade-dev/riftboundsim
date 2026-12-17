"""Turn simple card text into expected, measurable effects for examples/textcheck.rs.

Only cards whose every effect sentence is recognised get a spec; the rest are skipped.
Usage: python3 tools/text_spec.py > /tmp/text_spec.json
"""
import json, re, sys

cards = json.load(open('crates/engine/data/cards.json'))['cards']
KW = r'(Action|Reaction|Repeat|Flow|Hidden|Legion|Accelerate|Deflect|Tank|Assault|Shield|Ganking|Temporary|Backline|Ambush|Deploy|Quick-Draw|Equip|Weaponmaster|Unique|Hunt|Disarm)'

def clean(t):
    t = re.sub(r'\([^)]*\)', '', t)
    out = []
    for l in t.split('\n'):
        l = l.strip()
        if not l: continue
        if re.match(r'^(\[' + KW + r'[^\]]*\]\s*(\[[^\]]*\]\s*)*)+$', l): continue
        out.append(l)
    return ' '.join(out)

def sentence(s):
    """Return (target, check) or None if not understood. target: 'enemy'|'small'|'friend'|None."""
    m = re.fullmatch(r'Draw (\d+)\.', s)
    if m: return None, ['draw', int(m[1])]
    m = re.fullmatch(r'Deal (\d+) to an? (enemy )?unit( at a battlefield)?\.', s)
    if m: return 'enemy', ['dmg', int(m[1])]
    m = re.fullmatch(r'Give an? (friendly |enemy )?unit ([+-])(\d+) \[S\] this turn\.', s)
    if m: return ('enemy' if m[2] == '-' else 'friend'), ['might', int(m[3]) * (1 if m[2] == '+' else -1)]
    m = re.fullmatch(r'Kill an? (enemy )?unit( at a battlefield)?( with (\d+) \[S\] or less)?\.', s)
    if m: return 'small', ['kill']
    m = re.fullmatch(r'\[Stun\] an? (enemy )?unit( at a battlefield)?\.', s)
    if m: return 'enemy', ['stun']
    m = re.fullmatch(r'Ready an? (friendly )?unit\.', s)
    if m: return 'friend', ['ready']
    m = re.fullmatch(r'\[Buff\] an? (friendly )?unit\.', s)
    if m: return 'friend', ['buff']
    m = re.fullmatch(r'Play an? (\d+) \[S\] ([A-Z][a-z]+(?: [A-Z][a-z]+)?) unit tokens?( here)?\.', s)
    if m: return None, ['token', m[2], int(m[1]), 1]
    m = re.fullmatch(r'Play (two|three|four) (\d+) \[S\] ([A-Z][a-z]+(?: [A-Z][a-z]+)?) unit tokens\.', s)
    if m: return None, ['token', m[3], int(m[2]), {'two': 2, 'three': 3, 'four': 4}[m[1]]]
    m = re.fullmatch(r'Play a Gold gear token( exhausted)?\.', s)
    if m: return None, ['gold', 1]
    m = re.fullmatch(r'Channel (\d+) runes? exhausted\.', s)
    if m: return None, ['channel', int(m[1])]
    m = re.fullmatch(r'Draw (\d+) and channel (\d+) runes? exhausted\.', s)
    if m: return None, ['draw+channel', int(m[1]), int(m[2])]
    m = re.fullmatch(r'Gain (\d+) XP\.', s)
    if m: return None, ['xp', int(m[1])]
    m = re.fullmatch(r'\[Burn (\d+)\]\.', s)
    if m: return None, ['burn', int(m[1])]
    m = re.fullmatch(r'Return an? (enemy |friendly )?unit( at a battlefield)?( with (\d+) \[S\] or less)? to its owner\'s hand\.', s)
    if m: return ('small' if not m[1] or m[1] == 'enemy ' else 'friend'), ['bounce']
    m = re.fullmatch(r'Banish an? (enemy )?unit( at a battlefield)?\.', s)
    if m: return 'small', ['banish']
    return None

specs, skipped = [], 0
for c in cards:
    if c.get('super') == 'Token': continue
    if c['type'] not in ('Spell', 'Unit'): continue
    t = clean(c['text'] or '')
    if c['type'] == 'Unit':
        m = re.fullmatch(r'(?:I enter ready\. )?When you play me, (.*)', t)
        if not m: continue
        body = m[1][0].upper() + m[1][1:]
    else:
        body = t
    if not body: continue
    sents = [s.strip() for s in re.split(r'(?<=\.)\s+', body) if s.strip()]
    target, checks, ok = None, [], True
    for s in sents:
        r = sentence(s)
        if r is None: ok = False; break
        tg, ch = r
        if tg:
            if target and target != tg: ok = False; break
            target = tg
        checks.append(ch)
    if not ok: skipped += 1; continue
    specs.append({'name': c['name'], 'full': c['full'], 'type': c['type'], 'target': target, 'checks': checks, 'text': t})
json.dump(specs, sys.stdout, indent=1)
print(f'{len(specs)} specs, {skipped} skipped', file=sys.stderr)
