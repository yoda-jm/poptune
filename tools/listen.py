"""Blind listening page (docs/spec.md 9.5): one HTML file, sounds inside. Keep it out of the repository.

usage: listen.py WORKDIR out.html label=file.wav [label=file.wav ...]
Needs numpy, soundfile, pyworld and the rubberband program (the engines ours is compared with)."""
import base64, io, json, os, random, subprocess, sys
import numpy as np, soundfile as sf, pyworld

EXE = os.path.join(os.path.dirname(os.path.abspath(__file__)), '../target/release/poptune')
LEN = 4.5


def ours(path, proj, cmds, out):
    subprocess.run([EXE, 'apply', proj, *map(json.dumps, cmds)], check=True)
    subprocess.run([EXE, 'render', proj, '-o', out], check=True)
    subprocess.run([EXE, 'apply', proj, *['undo'] * len(cmds)], check=True)
    return sf.read(out)[0]


def rubber(x, sr, s, work):
    a, b = work + '/rb_in.wav', work + '/rb_out.wav'
    sf.write(a, x, sr, subtype='FLOAT')
    subprocess.run(['rubberband', '-q', '-3', '-F', '-p', str(s), a, b], check=True)
    y = sf.read(b)[0]
    return np.r_[y, np.zeros(max(0, len(x) - len(y)))][:len(x)]


def world(x, sr, s, low):
    f0, t = pyworld.harvest(x, sr, f0_floor=40 if low else 120, f0_ceil=500 if low else 1300)
    sp, ap = pyworld.cheaptrick(x, f0, t, sr), pyworld.d4c(x, f0, t, sr)
    y = pyworld.synthesize(f0 * 2 ** (s / 12), sp, ap, sr)
    return np.r_[y, np.zeros(max(0, len(x) - len(y)))][:len(x)]


def flac(y, sr, level):
    y = y * level / max(1e-9, np.sqrt(np.mean(y ** 2)))
    n = int(.02 * sr)
    y = np.clip(y, -1, 1)
    y[:n] *= np.linspace(0, 1, n)
    y[-n:] *= np.linspace(1, 0, n)
    b = io.BytesIO()
    sf.write(b, y, sr, format='FLAC', subtype='PCM_16')
    return 'data:audio/flac;base64,' + base64.b64encode(b.getvalue()).decode()


def main():
    work, out = sys.argv[1:3]
    os.makedirs(work, exist_ok=True)
    rnd = random.Random(20251225)
    first, second = [], []
    for spec in sys.argv[3:]:
        label, path = spec.split('=', 1)
        x, sr = sf.read(path)
        x = x if x.ndim == 1 else x[:, 0]
        proj = f'{work}/{label}.poptune'
        subprocess.run(['rm', '-rf', proj], check=True)
        subprocess.run([EXE, 'new', path, '-o', proj], check=True)
        notes = json.load(open(proj + '/project.json'))['notes']
        ids = [n['id'] for n in notes]
        low = np.median([n['pitch'] for n in notes]) < 55
        dev = lambda n: abs(n['pitch'] - round(n['pitch']))
        # excerpts: most to correct first, all over the song, starting just before a note
        cand = []
        for i, n in enumerate(notes):
            a = max(0, n['start'] - int(.1 * sr))
            b = a + int(LEN * sr)
            if b > len(x) or (i and notes[i - 1]['start'] + notes[i - 1]['len'] > a + .05 * sr):
                continue
            inn = [m for m in notes if a <= m['start'] and m['start'] + m['len'] <= b]
            sung = sum(m['len'] for m in inn)
            if sung > .6 * (b - a):
                cand.append((-sum(dev(m) * m['len'] for m in inn) / sung, a, b))
        cand.sort()
        pick = []
        for c in cand:
            if all(c[1] >= p[2] or c[2] <= p[1] for p in pick):
                pick.append(c)
        perfect = ours(path, proj, [dict(op='perfect', ids=ids)], work + '/p.wav')
        for _, a, b in pick[:5]:
            lv = .12
            vs = [('original', flac(x[a:b], sr, lv)), ('corrige', flac(perfect[a:b], sr, lv))]
            rnd.shuffle(vs)
            first.append(dict(who=label, at=round(a / sr, 1), v=vs))
        for (_, a, b), s in zip(rnd.sample(pick, len(pick))[:4], (1, -2, 3, -5)):
            moved = ours(path, proj, [dict(op='transpose', ids=ids, by=s, keep=True)], work + '/t.wav')
            pad = int(.5 * sr)
            a0 = max(0, a - pad)
            seg = x[a0:b + pad]
            cut = slice(a - a0, b - a0)
            vs = [('poptune', moved[a:b]), ('rubberband', rubber(seg, sr, s, work)[cut]), ('world', world(seg.copy(), sr, s, low)[cut])]
            vs = [(k, flac(y, sr, .12)) for k, y in vs]
            rnd.shuffle(vs)
            second.append(dict(who=label, at=round(a / sr, 1), shift=s, ref=flac(x[a:b], sr, .12), v=vs))
    rnd.shuffle(first)
    rnd.shuffle(second)
    page = open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'listen.html')).read()
    open(out, 'w').write(page.replace('/*DATA*/null', json.dumps(dict(first=first, second=second))))
    print(out, len(first), len(second), os.path.getsize(out) // 1000, 'kB')


main()
