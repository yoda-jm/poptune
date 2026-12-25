//! Cutting the curve into notes: Viterbi over rest + semitone states, then a split at level dips.
//! The method of PopRecord's `flex.ts`; constants tuned on 2026-12-25 against Logic's notes on one bass and
//! three soprano recordings (docs/engines.md 2.3). The optimum is flat: small changes cost little.

use crate::detect::r4;
use crate::dsp::median;
use crate::model::Note;

const SWITCH: f64 = 20.0;
const SIGMA: f64 = 0.8;
/// Depth of a level dip that separates two notes (dB), and how far its sides are looked for (frames).
const DIP: f64 = 3.0;
const SIDE: usize = 10;
/// Two cuts are at least this far apart, and shorter pieces join their neighbour (frames).
const PIECE: usize = 6;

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
