//! What the renderer needs to know about the source, computed once: which frames are really periodic,
//! and the marks (one per voice period, every 5 ms elsewhere) at which the sound is cut into grains.

use crate::dsp::midi_to_hz;
use crate::model::Analysis;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// periodic: shifted by periods
    Voiced,
    /// consonant, breath: copied, its length is kept as far as possible
    Unvoiced,
    /// background: takes up the time changes
    Quiet,
}

#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub pos: f64,
    pub voiced: bool,
}

pub struct Prepared {
    pub class: Vec<Class>,
    pub marks: Vec<Mark>,
}

/// Correlation of the period before `c` with the one after it, best over +-6 % of the period.
fn periodicity(x: &[f32], c: usize, t: f64) -> f64 {
    let w = t as usize;
    let d = (w / 16).max(1);
    if c < w + d || c + w + d >= x.len() {
        return 0.0;
    }
    let st = (w / 200).max(1);
    let mut best = 0.0f64;
    for lag in w - d..=w + d {
        let (mut ab, mut aa, mut bb) = (0.0, 1e-12, 1e-12);
        let mut i = 0;
        while i < w {
            let (p, q) = (x[c - lag + i] as f64, x[c + i] as f64);
            ab += p * q;
            aa += p * p;
            bb += q * q;
            i += st;
        }
        best = best.max(ab / libm::sqrt(aa * bb));
    }
    best
}

/// The distance near `t` at which the waveform around `p` repeats, in direction `dir`.
fn next_period(x: &[f32], p: f64, t: f64, dir: f64) -> Option<f64> {
    let c = crate::dsp::round_up(p) as isize;
    let half = (t * 0.6) as isize + 1;
    let (lo, hi) = ((t * 0.85) as isize, (t * 1.15) as isize + 1);
    let sg = dir as isize;
    let st = (half / 100).max(1);
    let get = |i: isize| if i >= 0 && (i as usize) < x.len() { x[i as usize] as f64 } else { 0.0 };
    let corr = |lag: isize| {
        let (mut ab, mut aa, mut bb) = (0.0, 1e-12, 1e-12);
        let mut i = -half;
        while i <= half {
            let (u, v) = (get(c + i), get(c + sg * lag + i));
            ab += u * v;
            aa += u * u;
            bb += v * v;
            i += st;
        }
        ab / libm::sqrt(aa * bb)
    };
    let v: Vec<f64> = (lo - 1..=hi + 1).map(corr).collect();
    let i = (1..v.len() - 1).fold(1, |a, b| if v[b] > v[a] { b } else { a });
    if v[i] < 0.3 {
        return None;
    }
    let den = v[i - 1] - 2.0 * v[i] + v[i + 1];
    let d = if den < 0.0 { (0.5 * (v[i - 1] - v[i + 1]) / den).clamp(-0.5, 0.5) } else { 0.0 };
    Some((lo - 1 + i as isize) as f64 + d)
}

pub fn prepare(x: &[f32], a: &Analysis) -> Prepared {
    let (n, hop) = (a.frames.len(), a.hop);
    let rate = a.rate as f64;
    let top = a.frames.iter().map(|f| f.level).fold(-120.0, f64::max);
    let period = |k: usize| rate / midi_to_hz(a.frames[k.min(n - 1)].midi);
    let p: Vec<f64> = (0..n)
        .map(|k| if a.frames[k].voiced { periodicity(x, k * hop, period(k)) } else { 0.0 })
        .collect();
    // hysteresis: a voiced stretch starts above 0.6 and lasts while above 0.4
    let mut v: Vec<bool> = p.iter().map(|&c| c >= 0.6).collect();
    for k in 1..n {
        v[k] |= v[k - 1] && p[k] >= 0.4;
    }
    for k in (0..n.saturating_sub(1)).rev() {
        v[k] |= v[k + 1] && p[k] >= 0.4;
    }
    // one odd frame does not cut a voice; fewer than three frames are not one
    for k in 1..n.saturating_sub(1) {
        if !v[k] && v[k - 1] && v[k + 1] && a.frames[k].voiced {
            v[k] = true;
        }
    }
    let mut runs = vec![];
    let mut k = 0;
    while k < n {
        let mut j = k;
        while j < n && v[j] {
            j += 1;
        }
        if j - k >= 3 {
            runs.push((k, j));
        } else {
            v[k..j].fill(false);
        }
        k = j + 1;
    }
    let class = (0..n)
        .map(|k| match (v[k], a.frames[k].level > top - 40.0) {
            (true, _) => Class::Voiced,
            (_, true) => Class::Unvoiced,
            _ => Class::Quiet,
        })
        .collect();

    let mut voiced: Vec<Vec<f64>> = vec![];
    let mut floor = 0.0f64;
    for (a0, b0) in runs {
        let lo = ((a0 * hop) as f64 - hop as f64 / 2.0).max(floor);
        let hi = ((b0 - 1) as f64 * hop as f64 + hop as f64 / 2.0).min(x.len() as f64 - 1.0);
        let at = |s: f64| period(crate::dsp::round_up(s / hop as f64).max(0.0) as usize);
        let loud = (a0..b0).fold(a0, |m, k| if a.frames[k].level > a.frames[m].level { k } else { m });
        let c = (loud * hop) as f64;
        let t = at(c);
        let (i0, i1) = ((c - t / 2.0).max(lo) as usize, ((c + t / 2.0).min(hi) as usize).max(lo as usize));
        let seed = (i0..=i1.min(x.len() - 1)).fold(i0, |m, i| if x[i].abs() > x[m].abs() { i } else { m }) as f64;
        let walk = |dir: f64| {
            let mut out = vec![];
            let mut s = seed;
            loop {
                let t = at(s);
                let d = next_period(x, s, t, dir).unwrap_or(t);
                s += dir * d;
                if s < lo || s > hi {
                    return out;
                }
                out.push(s);
            }
        };
        let mut m = walk(-1.0);
        m.reverse();
        m.push(seed);
        m.extend(walk(1.0));
        if m.len() >= 3 {
            floor = m[m.len() - 1] + 1.0;
            voiced.push(m);
        }
    }
    // elsewhere: evenly spaced whole samples, about 5 ms apart
    let step = rate / 200.0;
    let mut marks: Vec<Mark> = vec![];
    let fill = |marks: &mut Vec<Mark>, from: f64, to: f64| {
        let k = libm::ceil((to - from) / step - 0.25).max(1.0) as usize;
        for i in 1..k {
            let pos = crate::dsp::round_up(from + (to - from) * i as f64 / k as f64);
            marks.push(Mark { pos, voiced: false });
        }
    };
    marks.push(Mark { pos: 0.0, voiced: false });
    for m in voiced {
        if m[0] <= 0.0 {
            continue;
        }
        let from = marks[marks.len() - 1].pos;
        fill(&mut marks, from, m[0]);
        marks.extend(m.iter().map(|&pos| Mark { pos, voiced: true }));
    }
    let from = marks[marks.len() - 1].pos;
    let end = x.len() as f64;
    if end > from {
        fill(&mut marks, from, end);
        marks.push(Mark { pos: end, voiced: false });
    }
    marks.dedup_by(|b, a| b.pos <= a.pos);
    Prepared { class, marks }
}
