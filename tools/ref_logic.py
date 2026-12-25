"""Reference tests T-L1..T-L8: our analysis against Logic's own, on files analysed by Logic.

usage: ref_logic.py DIR [poptune binary]
DIR holds Logic-analysed .aif files (never in this repository). The EAFP chunk is read here."""
import json, plistlib, struct, subprocess, sys, tempfile, os
import numpy as np

H = 441


def eafp(path):
    b = open(path, 'rb').read()
    o = 12
    while o + 8 <= len(b):
        k, n = b[o:o + 4], struct.unpack_from('>I', b, o + 4)[0]
        if k == b'EAFP':
            return b[o + 8:o + 8 + n]
        o += 8 + n + (n & 1)
    return None


def logic(path):
    f = eafp(path)
    if f is None:
        return None
    o, fr = 100, []
    while o + 81 <= len(f) and f[o] == 6 and f[o + 27] == 2 and f[o + 54] == 3:
        fr.append((struct.unpack_from('<Q', f, o + 11)[0], struct.unpack_from('<f', f, o + 1)[0],
                   struct.unpack_from('<f', f, o + 28)[0], struct.unpack_from('<f', f, o + 55)[0]))
        o += 81
    o, notes = o + 10, []
    while o < len(f):
        s, l = struct.unpack_from('<QQ', f, o + 1)
        notes.append((s, l, struct.unpack_from('<f', f, o + 18)[0]))
        o += 31 + struct.unpack_from('<I', f, o + 27)[0]
    return np.array(fr), notes


def match(ref, est, tol):
    used, hit = set(), []
    for i, r in enumerate(ref):
        d = np.abs(est - r)
        for j in np.argsort(d):
            if d[j] > tol:
                break
            if j not in used:
                used.add(j)
                hit.append((i, j))
                break
    return hit


def f1(hit, a, b):
    p, r = len(hit) / b, len(hit) / a
    return 2 * p * r / (p + r) if hit else 0.0


def compare(path, a):
    fr, notes = logic(path)
    n = len(a['frames'])
    k = (fr[:, 0] / H).astype(int)
    ok = k < n
    m, v, lvl = np.zeros(n), np.zeros(n, bool), np.full(n, -120.0)
    m[k[ok]], v[k[ok]], lvl[k[ok]] = fr[ok, 2], fr[ok, 3] > 0, fr[ok, 1]
    inside = np.zeros(n, bool)
    for s, l, _ in notes:
        inside[int(np.ceil(s / H)):int((s + l) / H)] = True
    om = np.array([f['midi'] for f in a['frames']])
    ov = np.array([f['voiced'] for f in a['frames']])
    base = v & inside
    d = 100 * (om - m)[base & ov]
    S = np.array([x[0] for x in notes])
    E = np.array([x['start'] for x in a['notes']])
    h50 = match(S, E, 2205)
    quiet = ~v & (lvl < -45)
    return dict(notes=f'{len(E)}/{len(S)}', F50=f1(h50, len(S), len(E)), F20=f1(match(S, E, 882), len(S), len(E)),
                pitch=np.mean([abs(notes[i][2] - a['notes'][j]['pitch']) < .5 for i, j in h50]),
                gap=np.median(np.abs(d)), in50=np.mean(np.abs(d) <= 50), voiced=(base & ov).sum() / base.sum(),
                octave=np.mean(np.abs(d) >= 600), noise=(quiet & ov).sum() / max(1, quiet.sum()))


if __name__ == '__main__':
    exe = sys.argv[2] if len(sys.argv) > 2 else os.path.join(os.path.dirname(__file__), '../target/release/poptune')
    for name in sorted(os.listdir(sys.argv[1])):
        p = os.path.join(sys.argv[1], name)
        if not name.lower().endswith(('.aif', '.aiff')) or eafp(p) is None:
            continue
        with tempfile.NamedTemporaryFile(suffix='.json') as t:
            subprocess.run([exe, 'analyse', p, '-o', t.name], check=True)
            a = json.load(open(t.name))
        r = compare(p, a)
        print(f'{name[:26]:26}', ' '.join(f'{k}={x:.3f}' if isinstance(x, float) else f'{k}={x}' for k, x in r.items()))
