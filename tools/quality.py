"""Tests T-A4, T-A10..T-A12, T-P1 on real recordings: every note moved, the result measured by Praat.

usage: quality.py WORKDIR file.wav|file.aif [...]
WORKDIR receives the rendered files; keep it out of the repository. Needs numpy, soundfile, parselmouth."""
import json, os, subprocess, sys, time
import numpy as np, soundfile as sf, parselmouth

EXE = os.path.join(os.path.dirname(os.path.abspath(__file__)), '../target/release/poptune')


def run(*a):
    t = time.time()
    subprocess.run([EXE, *a], check=True)
    return time.time() - t


def praat(x, sr, bass):
    p = parselmouth.Sound(x, sr).to_pitch_ac(0.01, 40 if bass else 75, very_accurate=False, pitch_ceiling=600 if bass else 1300)
    f = p.selected_array['frequency']
    return p.xs(), np.where(f > 0, 69 + 12 * np.log2(np.maximum(f, 1) / 440), np.nan)


def band(x, sr, lo, hi, t, w=.02):
    n = int(w * sr)
    out = []
    for c in t:
        i = int(c * sr) - n // 2
        s = x[max(0, i):i + n]
        if len(s) < n:
            out.append(np.nan)
            continue
        S = np.abs(np.fft.rfft(s * np.hanning(n))) ** 2
        f = np.fft.rfftfreq(n, 1 / sr)
        out.append(10 * np.log10(S[(f >= lo) & (f < hi)].sum() + 1e-15))
    return np.array(out)


def clicks(x, sr):
    """Peak of the high-passed sound per 5 ms, dB."""
    X = np.fft.rfft(x)
    X[np.fft.rfftfreq(len(x), 1 / sr) < 8000] = 0
    y = np.abs(np.fft.irfft(X, len(x)))
    n = int(.005 * sr)
    return 20 * np.log10(y[:len(y) // n * n].reshape(-1, n).max(1) + 1e-6)


def main():
    work = sys.argv[1]
    os.makedirs(work, exist_ok=True)
    for path in sys.argv[2:]:
        tag = os.path.basename(path).rsplit('.', 1)[0].replace(' ', '_')
        x, sr = sf.read(path)
        x = x if x.ndim == 1 else x[:, 0]
        proj = os.path.join(work, tag + '.poptune')
        subprocess.run(['rm', '-rf', proj], check=True)
        ta = run('new', path, '-o', proj)
        notes = json.load(open(proj + '/project.json'))['notes']
        fr = json.load(open(proj + '/analysis.json'))['frames']
        bass = np.median([n['pitch'] for n in notes]) < 55
        t0, m0 = praat(x, sr, bass)
        ids = [n['id'] for n in notes]
        lvl = np.array([f['level'] for f in fr]); vo = np.array([f['voiced'] for f in fr])
        loud = np.flatnonzero(~vo & (lvl > lvl.max() - 35)) / 100
        inside = np.zeros(len(t0), bool)
        for n in notes:
            inside |= (t0 > n['start'] / sr + .04) & (t0 < (n['start'] + n['len']) / sr - .04)
        print(f'{tag}: {len(notes)} notes, analysis {len(x) / sr / ta:.0f} x real time')
        run('render', proj, '-o', work + '/null.wav')
        y, _ = sf.read(work + '/null.wav', dtype='float32')
        print('  null test', 'exact' if np.array_equal(y, x.astype('float32')) else 'DIFFERENT')
        c0, h0 = clicks(x, sr), band(x, sr, 4000, 12000, loud)
        for by in (1, -1, 2, -2, 5, -5):
            cmd = dict(op='transpose', ids=ids, by=by, keep=True)
            run('apply', proj, json.dumps(cmd))
            out = f'{work}/{tag}_{by:+d}.wav'
            tr = run('render', proj, '-o', out)
            run('apply', proj, 'undo')
            y, _ = sf.read(out)
            t1, m1 = praat(y, sr, bass)
            k = inside & ~np.isnan(m0)
            both = k & ~np.isnan(m1)
            e = 100 * np.abs(m1 - m0 - by)[both]
            r = []
            for n in notes:
                a, b = n['start'], n['start'] + n['len']
                r.append(10 * np.log10((y[a:b] ** 2).mean() / (x[a:b] ** 2).mean()))
            c1 = clicks(y, sr)
            up = c1 - np.maximum(np.maximum(c0, np.r_[c0[1:], -120]), np.r_[-120, c0[:-1]])
            up = up[c1 > c1.max() - 40]
            dh = band(y, sr, 4000, 12000, loud) - h0
            print(f'  {by:+d}: pitch median {np.median(e):.1f} p95 {np.percentile(e, 95):.1f} c, octave {np.mean(e > 600):.3%}, '
                  f'voice lost {1 - both.sum() / k.sum():.2%}; level median {np.median(r):+.2f} worst {np.max(np.abs(r)):.1f} dB; '
                  f'clicks p99 {np.percentile(up, 99):.1f} max {up.max():.1f} dB; consonants {np.nanmedian(np.abs(dh)):.2f} dB; '
                  f'render {len(x) / sr / tr:.0f} x')


main()
