"""Classify every changed coefficient of the rotor conversions (develop vs round-2 HEAD)."""
import struct, sys, pathlib, math, collections
run = pathlib.Path(sys.argv[1])
def data(rev):
    d = {}
    for s in open(run / rev / 'out'):
        parts = s.split()
        if len(parts) >= 2 and '/' in parts[0] and parts[1].startswith('bits='):
            hexes = [parts[1][5:]]
            for tok in parts[2:]:
                if tok.startswith('values='):
                    break
                hexes.append(tok)
            d[parts[0]] = [struct.unpack('>d', bytes.fromhex(h))[0] for h in hexes]
    return d
a, b = data('base'), data('head')
def tobits(x): return struct.unpack('>Q', struct.pack('>d', x))[0]
def ulps(x, y):
    if x == y: return 0
    if math.isnan(x) or math.isnan(y): return math.inf
    if (x < 0) != (y < 0): return math.inf
    return abs(tobits(x) - tobits(y))
for tag in ('rotor', 'typed', 'obs'):
    keys = sorted(k for k in a if k.startswith(tag + '/'))
    changed = [k for k in keys if a[k] != b[k]]
    cls = collections.Counter(); detail = collections.defaultdict(list)
    max_away = 0
    for k in changed:
        for i, (x, y) in enumerate(zip(a[k], b[k])):
            if x == y: continue
            u = ulps(x, y)
            if math.isnan(x) or math.isnan(y):
                c = 'nan'
            elif abs(x) < 1e-14 and abs(y) >= 1e-14:
                c = 'prune-recovery (base 0/pruned -> true value)'
            elif abs(x) < 1e-14 and abs(y) < 1e-14:
                c = 'near-zero both'
            else:
                c = 'rounding' if u <= 16 else 'rounding >16 ulp'
                max_away = max(max_away, u)
            cls[c] += 1
            detail[c].append((k, i, x, y, u))
    print(f'== {tag}: {len(changed)}/{len(keys)} rows changed; changed coefficients by class: {dict(cls)}; max ulp away from zero: {max_away}')
    for c in ('rounding >16 ulp', 'nan', 'near-zero both'):
        for row in detail[c][:12]:
            print('   ', c, row[0], 'coeff', row[1], repr(row[2]), '->', repr(row[3]), f'{row[4]} ulp')
    if cls.get('prune-recovery (base 0/pruned -> true value)'):
        ex = detail['prune-recovery (base 0/pruned -> true value)']
        print('    prune-recovery examples:', [(r[0], r[1], r[3]) for r in ex[:4]], '... total', len(ex))
