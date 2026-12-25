//! Cutting the curve into notes: Viterbi over rest + semitone states, then a split at level dips.
//! The method of PopRecord's `flex.ts`; constants tuned on 2026-12-25 against Logic's notes on one bass and
//! three soprano recordings (docs/engines.md 2.3). The optimum is flat: small changes cost little.
//!
//! A second opinion then looks at the spectrum (`rise`): a consonant or a new attack shows there even when
//! neither the pitch nor the level moves. It adds the cuts that were missed, puts each cut on its attack and
//! takes back the ones where nothing happens (docs/engines.md 2.4).

use crate::detect::r4;
use crate::dsp::{decimate, median, Fft};
use crate::model::Note;
use core::f64::consts::PI;

const SWITCH: f64 = 20.0;
const SIGMA: f64 = 0.8;
/// Depth of a level dip that separates two notes (dB), and how far its sides are looked for (frames).
const DIP: f64 = 3.0;
const SIDE: usize = 10;
/// Two cuts are at least this far apart, and shorter pieces join their neighbour (frames).
const PIECE: usize = 6;
/// Spectral rise (dB) that makes a cut of its own; with a pitch change; that places a cut; and under which
/// a cut without a pitch change is none.
const ATTACK: f64 = 9.0;
const ATTACK_STEP: f64 = 6.0;
const ATTACK_NEAR: f64 = 6.0;
const NOTHING: f64 = 4.0;
/// How far a cut looks for its attack, and the distance between two attacks (frames).
const REACH: usize = 4;
const APART: usize = 8;
const BANDS: usize = 32;

/// How much the spectrum rises at each frame: the 20 ms after against the 20 ms before, in 32 mel bands
/// from 80 Hz to 7.8 kHz, falling bands counted as zero. Mean over the bands, dB.
pub fn rise(x: &[f32], rate: u32, hop: usize, n: usize) -> Vec<f64> {
    let factor = ((rate as f64 / 16000.0) as usize).max(1);
    let y = decimate(x, factor);
    let sr = rate as f64 / factor as f64;
    let w = (0.025 * sr) as usize;
    let size = w.next_power_of_two();
    let fft = Fft::new(size);
    let win: Vec<f64> = (0..w).map(|i| 0.5 - 0.5 * libm::cos(2.0 * PI * (i as f64 + 0.5) / w as f64)).collect();
    let mel = |f: f64| 2595.0 * libm::log10(1.0 + f / 700.0);
    let (lo, hi) = (mel(80.0), mel(7800.0f64.min(0.45 * sr)));
    let width = (hi - lo) / (BANDS + 1) as f64;
    let share: Vec<f64> = (0..=size / 2).map(|i| (mel(i as f64 * sr / size as f64) - lo) / width).collect();
    let (mut re, mut im) = (vec![0.0; size], vec![0.0; size]);
    let mut bands = vec![[0.0f64; BANDS]; n];
    let mut total = vec![0.0; n];
    for k in 0..n {
        let from = (k * hop) as isize / factor as isize - (w / 2) as isize;
        re.iter_mut().for_each(|v| *v = 0.0);
        im.iter_mut().for_each(|v| *v = 0.0);
        for (i, v) in win.iter().enumerate() {
            let p = from + i as isize;
            if p >= 0 && (p as usize) < y.len() {
                re[i] = y[p as usize] * v;
            }
        }
        fft.run(&mut re, &mut im, false);
        for (i, &u) in share.iter().enumerate() {
            let e = re[i] * re[i] + im[i] * im[i];
            total[k] += e;
            // triangles: band b is centred on b + 1
            let b = libm::floor(u) as isize;
            let f = u - b as f64;
            for (b, g) in [(b - 1, 1.0 - f), (b, f)] {
                if (0..BANDS as isize).contains(&b) {
                    bands[k][b as usize] += g * e;
                }
            }
        }
    }
    let mut t = total;
    t.sort_by(|a, b| a.total_cmp(b));
    let floor = t.get(n * 9 / 10).map_or(0.0, |v| v * 1e-7) + 1e-20;
    for v in bands.iter_mut().flatten() {
        *v = 10.0 * libm::log10(*v + floor);
    }
    (0..n)
        .map(|k| {
            if k < 2 || k + 2 >= n {
                return 0.0;
            }
            let up = |b: usize| bands[k + 1][b] + bands[k + 2][b] - bands[k - 1][b] - bands[k - 2][b];
            (0..BANDS).map(|b| (0.5 * up(b)).max(0.0)).sum::<f64>() / BANDS as f64
        })
        .collect()
}

/// The second opinion on the cuts between touching pieces.
fn attacks(segs: Vec<(usize, usize)>, m: &[f64], v: &[bool], rise: &[f64]) -> Vec<(usize, usize)> {
    let n = m.len();
    let side = |r: core::ops::Range<usize>| {
        let mut p: Vec<f64> = r.filter(|&k| k < n && v[k]).map(|k| m[k]).collect();
        (p.len() >= 3).then(|| median(&mut p))
    };
    // does the pitch change here?
    let step = |k: usize| match (side(k.saturating_sub(9)..k.saturating_sub(1)), side(k + 2..k + 10)) {
        (Some(a), Some(b)) => (a - b).abs() > 0.5,
        _ => false,
    };
    let mut out: Vec<(usize, usize)> = vec![];
    for (a, b) in segs {
        let mut a = a;
        if let Some(l) = out.last_mut().filter(|l| l.1 == a) {
            let near = a.saturating_sub(REACH)..(a + REACH + 1).min(n);
            let top = near.fold(a, |t, k| if rise[k] > rise[t] { k } else { t });
            if rise[top] < NOTHING && !step(a) {
                l.1 = b;
                continue;
            }
            if rise[top] >= ATTACK_NEAR && top >= l.0 + 4 && top + 4 <= b {
                l.1 = top;
                a = top;
            }
        }
        out.push((a, b));
    }
    let mut cut: Vec<(usize, usize)> = vec![];
    for (a, b) in out {
        let mut found: Vec<(f64, usize)> = (a + PIECE..(b + 1).saturating_sub(PIECE))
            .filter(|&k| rise[k] >= ATTACK_STEP)
            .map(|k| (rise[k] + if step(k) { ATTACK - ATTACK_STEP } else { 0.0 }, k))
            .filter(|f| f.0 >= ATTACK)
            .collect();
        found.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)));
        let mut at: Vec<usize> = vec![];
        for (_, k) in found {
            if at.iter().all(|&u| u.abs_diff(k) >= APART) {
                at.push(k);
            }
        }
        at.sort_unstable();
        let mut from = a;
        for k in at.into_iter().chain(core::iter::once(b)) {
            cut.push((from, k));
            from = k;
        }
    }
    cut
}

fn path(m: &[f64], v: &[bool]) -> Vec<usize> {
    let t = m.len();
    let voiced = || (0..t).filter(|&k| v[k]).map(|k| m[k]);
    let lo = voiced().fold(f64::INFINITY, f64::min);
    let hi = voiced().fold(f64::NEG_INFINITY, f64::max);
    if !lo.is_finite() {
        return vec![0; t];
    }
    let s0 = libm::floor(lo) - 1.0;
    let states = (libm::ceil(hi) + 1.0 - s0) as usize + 2;
    let em = |k: usize, i: usize| match (i, v[k]) {
        (0, true) => -6.0,
        (0, false) => 0.0,
        (_, false) => -8.0,
        _ => {
            let d = (m[k] - (s0 + i as f64 - 1.0)) / SIGMA;
            -0.5 * d * d
        }
    };
    let mut d: Vec<f64> = (0..states).map(|i| em(0, i)).collect();
    let mut back = vec![0u16; t * states];
    let arg = |d: &[f64]| (1..d.len()).fold(0, |a, b| if d[b] > d[a] { b } else { a });
    for k in 1..t {
        let best = arg(&d);
        let sw = d[best] - SWITCH;
        for i in 0..states {
            let from = if d[i] >= sw { i } else { best };
            back[k * states + i] = from as u16;
        }
        for i in 0..states {
            d[i] = d[i].max(sw) + em(k, i);
        }
    }
    let mut out = vec![0; t];
    out[t - 1] = arg(&d);
    for k in (1..t).rev() {
        out[k - 1] = back[k * states + out[k]] as usize;
    }
    out
}

/// Notes and the frame spans [a, b) they come from.
pub fn notes(
    m: &[f64],
    v: &[bool],
    lvl: &[f64],
    rise: &[f64],
    hop: usize,
    samples: usize,
    rate: u32,
) -> (Vec<Note>, Vec<(usize, usize)>) {
    let n = m.len();
    if n == 0 {
        return (vec![], vec![]);
    }
    let p = path(m, v);
    let mut spans = vec![];
    let mut s = 0;
    for t in 1..=n {
        if t == n || p[t] != p[s] {
            if p[s] > 0 && t - s >= 8 {
                spans.push((s, t));
            }
            s = t;
        }
    }
    let top = |r: core::ops::Range<usize>| r.map(|u| lvl[u]).fold(f64::NEG_INFINITY, f64::max);
    let mut found: Vec<usize> = (SIDE..n.saturating_sub(SIDE))
        .filter(|&t| {
            let sides = top(t - SIDE..t).min(top(t + 1..t + SIDE + 1));
            (t - 3..=t + 3).all(|u| lvl[u] >= lvl[t]) && sides - lvl[t] >= DIP
        })
        .collect();
    // the deepest first
    found.sort_by(|&a, &b| lvl[a].total_cmp(&lvl[b]).then(a.cmp(&b)));
    let mut dips: Vec<usize> = vec![];
    for t in found {
        if dips.iter().all(|&d| d.abs_diff(t + 1) >= PIECE) {
            dips.push(t + 1);
        }
    }
    dips.sort_unstable();
    let mid = |a: usize, b: usize| {
        let mut v: Vec<f64> = (a..b).map(|k| m[k]).collect();
        median(&mut v)
    };
    let mut segs: Vec<(usize, usize)> = vec![];
    for (a, b) in spans {
        let mut from = a;
        for &c in dips.iter().filter(|&&c| c >= a + 4 && c + 4 <= b).chain(core::iter::once(&b)) {
            match segs.last_mut() {
                Some(l)
                    if l.1 == from
                        && (c - from < PIECE || l.1 - l.0 < PIECE)
                        && (mid(l.0, l.1) - mid(from, c)).abs() < 0.7 =>
                {
                    l.1 = c
                }
                _ => segs.push((from, c)),
            }
            from = c;
        }
    }
    let segs = attacks(segs, m, v, rise);
    let mut out: Vec<Note> = vec![];
    let min = (4 * hop).max((crate::model::MIN_NOTE * rate as f64) as usize);
    for (i, &(a, b)) in segs.iter().enumerate() {
        let (s, e) = ((a + 1) * hop, ((b + 1) * hop).min(samples));
        if e < s + min + hop {
            continue;
        }
        let mut ps: Vec<f64> = (a..b).filter(|&k| v[k]).map(|k| m[k]).collect();
        if ps.is_empty() {
            continue;
        }
        let share = ps.len() as f64 / (b - a) as f64;
        out.push(Note {
            id: String::new(),
            start: s as i64,
            len: (e - s) as i64,
            src_start: None,
            src_len: None,
            pitch: r4(median(&mut ps)),
            energy: r4((a..b).map(|k| lvl[k]).sum::<f64>() / (b - a) as f64),
            score: r4(share),
            slur: segs.get(i + 1).is_some_and(|nx| nx.0 <= b + 1),
            fine: 0.0,
            semi: 0,
            target: None,
            drift_in: 0,
            drift_out: 0,
            vibrato: 100,
            gain: 0.0,
            formant: 0,
            corr: 0,
        });
    }
    // near-silent notes (hum, breath): Logic's quietest sit about 20 dB under the median
    if !out.is_empty() {
        let mut es: Vec<f64> = out.iter().map(|n| n.energy).collect();
        let med = median(&mut es);
        out.retain(|n| n.energy >= med - 25.0);
    }
    (out, segs)
}
