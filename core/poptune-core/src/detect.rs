//! Pitch detection: normalised autocorrelation with a path search (Boersma 1993), then the clean-up that
//! follows how Logic draws its curve (docs/engines.md 4.1).

use crate::dsp::*;
use crate::model::*;
use crate::segment;
use core::f64::consts::PI;

pub const DETECTOR: &str = "ac-path-2";
pub const FMIN: f64 = 60.0;
pub const FMAX: f64 = 1100.0;

const CANDIDATES: usize = 10;
const VOICING: f64 = 0.45;
const OCTAVE_COST: f64 = 0.01;
const JUMP_COST: f64 = 0.35;
const SWITCH_COST: f64 = 0.14;
/// Frames this far under the loudest one are silence (dB).
const GATE: f64 = 45.0;

/// Level per frame: RMS over 50 ms, centred, minus the 1.8 dB that separates it from Logic's figure.
pub fn levels(x: &[f32], rate: u32, hop: usize) -> Vec<f64> {
    let n = x.len() / hop + 1;
    let half = (round_up(rate as f64 * 0.05) as usize) / 2;
    let mut sq = vec![0.0f64; x.len() + 1];
    for (i, &v) in x.iter().enumerate() {
        sq[i + 1] = sq[i] + v as f64 * v as f64;
    }
    (0..n)
        .map(|k| {
            let c = k * hop;
            let (a, b) = (c.saturating_sub(half), (c + half).min(x.len()));
            if b > a {
                10.0 * libm::log10((sq[b] - sq[a]) / (b - a) as f64 + 1e-12) - 1.8
            } else {
                -120.0
            }
        })
        .collect()
}

/// Pitch per frame (MIDI), None when unvoiced.
pub fn track(x: &[f32], rate: u32, hop: usize, lvl: &[f64], fmin: f64, fmax: f64) -> Vec<Option<f64>> {
    let n = lvl.len();
    let top = lvl.iter().cloned().fold(-120.0, f64::max);
    let factor = ((rate as f64 / 22050.0) as usize).max(1);
    let y = decimate(x, factor);
    let sr = rate as f64 / factor as f64;
    let w = (3.0 * sr / fmin) as usize | 1; // three periods of the lowest note
    let lag_max = ((sr / fmin) as usize + 2).min(w / 2);
    let lag_min = ((sr / fmax) as usize).max(2);
    let size = (w + lag_max + 32).next_power_of_two();
    let fft = Fft::new(size);
    let half = (w / 2) as isize;
    let win: Vec<f64> = (0..w).map(|i| 0.5 - 0.5 * libm::cos(2.0 * PI * (i as f64 + 0.5) / w as f64)).collect();
    let autocorr = |re: &mut Vec<f64>, im: &mut Vec<f64>| {
        fft.run(re, im, false);
        for i in 0..size {
            re[i] = re[i] * re[i] + im[i] * im[i];
            im[i] = 0.0;
        }
        fft.run(re, im, true);
    };
    let mut wr = vec![0.0; size];
    wr[..w].copy_from_slice(&win);
    let mut im = vec![0.0; size];
    autocorr(&mut wr, &mut im);
    let wr: Vec<f64> = (0..=lag_max + 8).map(|i| wr[i] / wr[0]).collect();

    // candidates: (MIDI, strength); the first is always "unvoiced"
    let mut cand: Vec<Vec<(f64, f64)>> = Vec::with_capacity(n);
    let peak_all = y.iter().fold(0.0f64, |m, v| m.max(v.abs())).max(1e-9);
    let mut re = vec![0.0; size];
    for k in 0..n {
        let mut c = vec![(0.0, VOICING)];
        let centre = (k * hop) as isize / factor as isize;
        if lvl[k] > top - GATE {
            re.iter_mut().for_each(|v| *v = 0.0);
            im.iter_mut().for_each(|v| *v = 0.0);
            let (mut mean, mut peak) = (0.0, 0.0f64);
            for i in 0..w {
                let p = centre - half + i as isize;
                if p >= 0 && (p as usize) < y.len() {
                    re[i] = y[p as usize];
                    mean += re[i];
                    peak = peak.max(re[i].abs());
                }
            }
            mean /= w as f64;
            for i in 0..w {
                re[i] = (re[i] - mean) * win[i];
            }
            autocorr(&mut re, &mut im);
            if re[0] > 1e-12 {
                let r0 = re[0];
                let r = |l: usize| re[l] / r0 / wr[l];
                c[0].1 = VOICING + (2.0 - (peak / peak_all) / 0.03 * (1.0 + VOICING)).max(0.0);
                let mut found: Vec<(f64, f64)> = vec![];
                for l in lag_min..lag_max {
                    let (a, b, d) = (r(l - 1), r(l), r(l + 1));
                    if b > 0.5 * VOICING && b > a && b >= d {
                        let (lag, v) = refine(&r, l, lag_max + 7);
                        let f = sr / lag;
                        if f < fmin || f > fmax {
                            continue;
                        }
                        let v = if v > 1.0 { 1.0 / v } else { v };
                        found.push((hz_to_midi(f), v + OCTAVE_COST * libm::log2(f / fmin)));
                    }
                }
                found.sort_by(|a, b| b.1.total_cmp(&a.1));
                found.truncate(CANDIDATES - 1);
                c.extend(found);
            }
        }
        cand.push(c);
    }
    // best path
    let voiced = |i: usize| i > 0;
    let mut score: Vec<f64> = cand[0].iter().map(|c| c.1).collect();
    let mut back: Vec<Vec<u8>> = vec![vec![0; cand[0].len()]];
    for k in 1..n {
        let mut s = Vec::with_capacity(cand[k].len());
        let mut b = Vec::with_capacity(cand[k].len());
        for (i, c) in cand[k].iter().enumerate() {
            let (mut best, mut arg) = (f64::NEG_INFINITY, 0u8);
            for (j, p) in cand[k - 1].iter().enumerate() {
                let cost = match (voiced(i), voiced(j)) {
                    (false, false) => 0.0,
                    (true, true) => JUMP_COST * (c.0 - p.0).abs() / 12.0,
                    _ => SWITCH_COST,
                };
                if score[j] - cost > best {
                    best = score[j] - cost;
                    arg = j as u8;
                }
            }
            s.push(best + c.1);
            b.push(arg);
        }
        score = s;
        back.push(b);
    }
    let mut out = vec![None; n];
    let mut i = (0..score.len()).fold(0, |a, b| if score[b] > score[a] { b } else { a });
    for k in (0..n).rev() {
        if i > 0 {
            out[k] = Some(cand[k][i].0);
        }
        i = back[k][i] as usize;
    }
    out
}

/// Top of a peak of `r` near lag `l`: sinc interpolation of the correlation, then a parabola on a fine grid.
fn refine(r: &impl Fn(usize) -> f64, l: usize, max: usize) -> (f64, f64) {
    let depth = 24usize.min(l).min(max.saturating_sub(l)).max(1);
    let at = |t: f64| {
        let b = libm::floor(t);
        let f = t - b;
        if f == 0.0 {
            return r(b as usize);
        }
        let b = b as isize;
        let s = libm::sin(PI * f) / PI;
        let mut acc = 0.0;
        for j in 0..depth as isize {
            for (i, d) in [(b - j, f + j as f64), (b + 1 + j, j as f64 + 1.0 - f)] {
                let i = i.unsigned_abs().min(max);
                let sg = if j % 2 == 0 { 1.0 } else { -1.0 };
                acc += r(i) * sg * s / d * (0.5 + 0.5 * libm::cos(PI * d / (depth as f64 + 1.0)));
            }
        }
        acc
    };
    let mut c = l as f64;
    let mut h = 0.5;
    let mut v = r(l);
    for _ in 0..4 {
        let (a, b) = (at(c - h), at(c + h));
        let den = a - 2.0 * v + b;
        let d = if den < 0.0 { (0.5 * (a - b) / den).clamp(-1.0, 1.0) } else { 0.0 };
        c += d * h;
        v = at(c);
        h *= 0.4;
    }
    (c, v)
}

/// The whole analysis: curve and notes.
pub fn analyse(x: &[f32], rate: u32, fmin: Option<f64>, fmax: Option<f64>) -> Analysis {
    let hop = round_up(rate as f64 / 100.0) as usize;
    let lvl = levels(x, rate, hop);
    let raw = track(x, rate, hop, &lvl, fmin.unwrap_or(FMIN), fmax.unwrap_or(FMAX));
    let n = lvl.len();
    let mut m: Vec<f64> = raw.iter().map(|v| v.unwrap_or(0.0)).collect();
    let mut v: Vec<bool> = raw.iter().map(|v| v.is_some()).collect();
    // octave slips: a frame an octave off its neighbours comes back
    // (compared with the curve as detected: a moved frame must not pull the next ones with it)
    let was = m.clone();
    for k in 2..n.saturating_sub(2) {
        if !v[k] {
            continue;
        }
        let ctx: Vec<f64> = [k - 2, k - 1, k + 1, k + 2].iter().filter(|&&u| v[u]).map(|&u| was[u] - was[k]).collect();
        let off = |sign: f64| ctx.iter().filter(|&&d| (d * sign - 12.0).abs() < 1.5).count();
        for sign in [1.0, -1.0] {
            // nearly all of them: at a real leap of an octave, half of the neighbours are on each side
            if ctx.len() >= 2 && off(sign) + 1 >= ctx.len().max(3) {
                m[k] = was[k] + 12.0 * sign;
            }
        }
    }
    // unvoiced gaps up to 120 ms between voiced frames: a straight glide
    let mut k = 0;
    while k < n {
        if v[k] {
            k += 1;
            continue;
        }
        let mut j = k;
        while j < n && !v[j] {
            j += 1;
        }
        if k > 0 && j < n && j - k <= 12 {
            let (a, b) = (m[k - 1], m[j]);
            for t in k..j {
                m[t] = a + (b - a) * (t - k + 1) as f64 / (j - k + 1) as f64;
                v[t] = true;
            }
        }
        k = j;
    }
    let (notes, segs) = segment::notes(&m, &v, &lvl, &segment::rise(x, rate, hop, n), hop, x.len(), rate);
    // inside a note the curve is never unvoiced, and octave slips are held
    for &(a, b) in &segs {
        let mut ps: Vec<f64> = (a..b).filter(|&k| v[k]).map(|k| m[k]).collect();
        if ps.is_empty() {
            continue;
        }
        let p = median(&mut ps);
        let mut last = p;
        for k in a..(b + 2).min(n) {
            if !v[k] {
                m[k] = last;
                v[k] = true;
            } else if (m[k] - p).abs() > 3.0 && k < b {
                m[k] = last;
            } else {
                last = m[k];
            }
        }
    }
    let frames = (0..n)
        .map(|k| Frame { level: r4(lvl[k]), midi: if v[k] { r4(m[k]) } else { UNVOICED_MIDI }, voiced: v[k] })
        .collect();
    Analysis { rate, hop, frames, notes }
}

/// Four decimals: short JSON, and the value used is the value saved.
pub fn r4(x: f64) -> f64 {
    round_up(x * 1e4) / 1e4
}
