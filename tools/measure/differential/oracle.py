"""Oracle for the quaternion -> rotor conversion: exact axis*sin(theta/2), cos(theta/2)
for the probe's f64 quaternion, in 80-digit decimal arithmetic. Scores base vs head."""
import struct, sys, pathlib, math, collections
from decimal import Decimal as D, getcontext
getcontext().prec = 90
def ddiv(a, b, n):  # a/b as Decimal from integers/Decimals
    return D(a) / D(b)
def dsqrt(x):
    # Newton on Decimal
    r = D(x).sqrt(); return r
PI = 10*D.acos if False else None
# pi via Machin: pi = 16 atan(1/5) - 4 atan(1/239)
def datan_inv(n):  # atan(1/n) by Taylor
    x = D(1)/D(n); x2 = x*x; term = x; s = term; k = 1
    while True:
        term *= -x2; add = term/(2*k+1)
        if abs(add) < D(10)**-95: break
        s += add; k += 1
    return s
PI = 16*datan_inv(5) - 4*datan_inv(239)
def datan(x):
    # argument reduction: atan(x) = atan(c) + atan((x-c)/(1+xc)), c = tan(pi/12) ~ 0.2679
    if x < 0: return -datan(-x)
    if x > 1: return PI/2 - datan(1/x)
    c = D('0.26794919243112270647255365849412763305719474618962')  # tan(pi/12)
    if x > c: return datan(c) + datan((x-c)/(1+x*c))
    x2 = x*x; term = x; s = term; k = 1
    while True:
        term *= -x2; add = term/(2*k+1)
        if abs(add) < D(10)**-95: break
        s += add; k += 1
    return s
def dsin(x):
    x2 = x*x; term = x; s = term; k = 1
    while True:
        term *= -x2/((2*k)*(2*k+1))
        if abs(term) < D(10)**-95: break
        s += term; k += 1
    return s
def dcos(x):
    x2 = x*x; term = D(1); s = term; k = 1
    while True:
        term *= -x2/((2*k-1)*(2*k))
        if abs(term) < D(10)**-95: break
        s += term; k += 1
    return s
def df(x): return D(float(x))  # exact value of the f64: Decimal(float) is exact; D(repr(x)) — the round-2 form — parsed the shortest decimal text instead (review round 3, R3.8)
def relerr(got, exact):
    if exact == 0: return D(0) if got == 0 else D('Inf')
    return abs((df(got) - exact)/exact)
run = pathlib.Path(sys.argv[1])
def data(rev):
    d = {}
    for s in open(run / rev / 'out'):
        parts = s.split()
        if len(parts) >= 2 and '/' in parts[0] and parts[1].startswith('bits='):
            hexes = [parts[1][5:]]
            for tok in parts[2:]:
                if tok.startswith('values='): break
                hexes.append(tok)
            d[parts[0]] = [struct.unpack('>d', bytes.fromhex(h))[0] for h in hexes]
    return d
a, b = data('base'), data('head')
verdict = collections.Counter(); worst = collections.defaultdict(lambda: (D(0), None))
rows = collections.defaultdict(list)
for k in sorted(a):
    if not (k.startswith('obs/') or k.startswith('typed/')): continue
    _, ang, x, y, z = k.split('/')
    ang, x, y, z = float(ang), float(x), float(y), float(z)
    # the probe's f64 quaternion (same ops as probe.rs)
    f = math.sin(ang*0.5) / math.sqrt(x*x + y*y + z*z)
    w, qx, qy, qz = math.cos(ang*0.5), x*f, y*f, z*f
    n = dsqrt(df(qx)**2 + df(qy)**2 + df(qz)**2)
    if n == 0:  # angle 0: the identity, no axis
        exact = {0: D(1), 3: D(0), 5: D(0), 6: D(0)}
        s = c = None
    else:
        half = datan(n/df(w)) if w > 0 else PI - datan(n/df(-w))
        s, c = dsin(half), dcos(half)
    # amari layout: scalar 0; e12 (idx 3) = -z*s/n ; e13 (idx 5) = +y*s/n ; e23 (idx 6) = -x*s/n
    if s is not None:
        exact = {0: c, 3: -df(qz)/n*s, 5: df(qy)/n*s, 6: -df(qx)/n*s}
    for i, e in exact.items():
        ea, eb = relerr(a[k][i], e), relerr(b[k][i], e)
        cmp = 'head-better' if eb < ea else ('equal' if eb == ea else 'head-worse')
        verdict[(k.split('/')[0], cmp)] += 1
        for rev, err in (('base', ea), ('head', eb)):
            if err > worst[(k.split('/')[0], rev)][0]: worst[(k.split('/')[0], rev)] = (err, (k, i))
        if cmp == 'head-worse': rows['head-worse'].append((k, i, float(ea), float(eb)))
for key in sorted(verdict): print(key, verdict[key])
for key in sorted(worst): print('max rel err', key, '%.3e' % float(worst[key][0]), worst[key][1])
for r in rows['head-worse'][:20]: print('  head-worse', r, 'base %.3e head %.3e' % (r[2], r[3]))
