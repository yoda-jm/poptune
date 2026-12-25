//! Breaths and sibilants: where they are, so that they can be shown and given a level of their own.
//!
//! The method and its thresholds are those of PitchNet's `BreathSibilanceDetector` (SessionLoops,
//! https://github.com/SessionLoops/PitchNet, GNU AGPL version 3), rewritten in Rust for PopTune's frames of
//! 10 ms and its own test of what is voiced. Changed on 2026-12-25; differences are listed in docs/engines.md 2.5.
//!
//! The correction never touches them: only periodic sound is shifted (`psola::Class`).

use crate::dsp::{round_up, Fft};
use crate::model::{Analysis, Noise, BREATH, SIBILANT};
use crate::psola::Class;
use core::f64::consts::PI;

/// Share of the energy over 3.5 kHz that makes a sibilant, dB over the background, dB under the voice.
const HISS: f64 = 0.35;
const OVER: f64 = 9.0;
const HISS_UNDER: f64 = 50.0;
/// A breath: dB under the voice, spectral centroid (Hz), most energy under 900 Hz, most periodicity.
const AIR_UNDER: f64 = 55.0;
const AIR: core::ops::RangeInclusive<f64> = 1000.0..=4500.0;
const AIR_LOW: f64 = 0.55;
const AIR_PERIODIC: f64 = 0.80;
/// Seconds: gaps closed; shortest sibilant and breath; a noise this long is a breath; this near, it touches
/// the voice; furthest from the voice.
const BRIDGE: f64 = 0.046;
const MIN_HISS: f64 = 0.035;
const MIN_AIR: f64 = 0.070;
const LONG: f64 = 0.150;
const TOUCH: f64 = 0.023;
const HISS_FAR: f64 = 0.175;
const AIR_FAR: f64 = 1.0;

struct Bands {
    level: f64,
    high_db: f64,
    upper_db: f64,
    high: f64,
    low: f64,
    centroid: f64,
}

fn hann(n: usize) -> Vec<f64> {
    (0..n).map(|i| 0.5 - 0.5 * libm::cos(2.0 * PI * i as f64 / n as f64)).collect()
}
fn db(e: f64) -> f64 {
    10.0 * libm::log10(e + 1e-20)
}
fn even(at_44100: f64, rate: f64) -> usize {
    (round_up(at_44100 * rate / 44100.0) as usize / 2 * 2).max(16)
}
fn percentile(v: &mut [f64], share: f64) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    let at = share * (v.len() - 1) as f64;
    let i = at as usize;
    v[i] + (at - i as f64) * (v[(i + 1).min(v.len() - 1)] - v[i])
}
fn read(x: &[f32], centre: usize, win: &[f64], re: &mut [f64], im: &mut [f64]) {
    re.fill(0.0);
    im.fill(0.0);
    let from = centre as isize - (win.len() / 2) as isize;
    for (i, w) in win.iter().enumerate() {
        let p = from + i as isize;
        if p >= 0 && (p as usize) < x.len() {
            re[i] = x[p as usize] as f64 * w;
        }
    }
}

fn bands(x: &[f32], a: &Analysis) -> Vec<Bands> {
    let rate = a.rate as f64;
    let win = hann(even(1024.0, rate));
    let size = win.len().next_power_of_two();
    let fft = Fft::new(size);
    let (mut re, mut im) = (vec![0.0; size], vec![0.0; size]);
    let top = 16000.0f64.min(0.475 * rate);
    (0..a.frames.len())
        .map(|k| {
            read(x, k * a.hop, &win, &mut re, &mut im);
            fft.run(&mut re, &mut im, false);
            let (mut e, mut c) = ([0.0; 3], 0.0);
            for i in 0..=size / 2 {
                let f = i as f64 * rate / size as f64;
                if f < 80.0 || f >= top {
                    continue;
                }
                let p = re[i] * re[i] + im[i] * im[i];
                e[if f < 900.0 { 0 } else if f < 3500.0 { 1 } else { 2 }] += p;
                c += p * f;
            }
            let all = e[0] + e[1] + e[2] + 1e-20;
            Bands { level: db(all), high_db: db(e[2]), upper_db: db(e[1] + e[2]), high: e[2] / all, low: e[0] / all, centroid: c / all }
        })
        .collect()
}

/// Highest normalised autocorrelation between 60 and 1100 Hz, under 4 kHz (Boersma 1993).
struct Periodicity {
    win: Vec<f64>,
    fft: Fft,
    own: Vec<f64>,
    re: Vec<f64>,
    im: Vec<f64>,
    rate: f64,
}
impl Periodicity {
    fn new(rate: f64) -> Self {
        let win = hann(even(2048.0, rate));
        let size = (2 * win.len()).next_power_of_two();
        let mut p = Periodicity { win, fft: Fft::new(size), own: vec![], re: vec![0.0; size], im: vec![0.0; size], rate };
        p.re[..p.win.len()].copy_from_slice(&p.win);
        p.correlate(size);
        p.own = p.re[..p.win.len()].to_vec();
        p
    }
    fn correlate(&mut self, keep: usize) {
        let n = self.re.len();
        self.fft.run(&mut self.re, &mut self.im, false);
        for i in 0..n {
            self.re[i] = if i.min(n - i) <= keep { self.re[i] * self.re[i] + self.im[i] * self.im[i] } else { 0.0 };
            self.im[i] = 0.0;
        }
        self.fft.run(&mut self.re, &mut self.im, true);
    }
    fn at(&mut self, x: &[f32], centre: usize) -> f64 {
        let ones = vec![1.0; self.win.len()];
        read(x, centre, &ones, &mut self.re, &mut self.im);
        let w = self.win.len();
        let mean = self.re[..w].iter().sum::<f64>() / w as f64;
        for (v, g) in self.re.iter_mut().zip(&self.win) {
            *v = (*v - mean) * g;
        }
        let keep = (4000.0 / (self.rate / self.re.len() as f64)) as usize;
        self.correlate(keep);
        let lags = (self.rate / 1100.0) as usize..((self.rate / 60.0) as usize).min(w / 2);
        let zero = self.re[0] + 1e-12;
        lags.fold(0.0f64, |m, l| m.max(self.re[l] / zero / (self.own[l] / self.own[0]))).min(1.0)
    }
}

fn runs(n: usize, on: impl Fn(usize) -> bool) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut k = 0;
    while k < n {
        let from = k;
        while k < n && on(k) {
            k += 1;
        }
        if k > from {
            out.push((from, k));
        }
        k += 1;
    }
    out
}

/// The breaths and sibilants of a take, in order. `class` says which frames are periodic.
pub fn find(x: &[f32], a: &Analysis, class: &[Class]) -> Vec<Noise> {
    let n = a.frames.len();
    let voiced: Vec<bool> = class.iter().map(|&c| c == Class::Voiced).collect();
    let b = bands(x, a);
    // digital silence says nothing about the background
    let heard: Vec<usize> = (0..n).filter(|&k| b[k].level > -100.0).collect();
    if heard.len() < 10 {
        return vec![];
    }
    let pick = |f: &dyn Fn(&Bands) -> f64, share: f64, only: &[usize]| percentile(&mut only.iter().map(|&k| f(&b[k])).collect::<Vec<_>>(), share);
    let high_floor = pick(&|b| b.high_db, 0.10, &heard);
    let upper_floor = pick(&|b| b.upper_db, 0.10, &heard);
    let sung: Vec<usize> = heard.iter().copied().filter(|&k| voiced[k]).collect();
    let voice = pick(&|b| b.level, 0.95, if sung.len() > 10 { &sung } else { &heard });

    // each frame by itself
    let mut per = Periodicity::new(a.rate as f64);
    let kind: Vec<u8> = (0..n)
        .map(|k| {
            let f = &b[k];
            if voiced[k] {
                0
            } else if f.high >= HISS && f.high_db > high_floor + OVER && f.level > voice - HISS_UNDER {
                SIBILANT
            } else if f.upper_db > upper_floor + OVER
                && f.level > voice - AIR_UNDER
                && AIR.contains(&f.centroid)
                && f.low <= AIR_LOW
                && per.at(x, k * a.hop) < AIR_PERIODIC
            {
                BREATH
            } else {
                0
            }
        })
        .collect();

    // joined across short gaps without a voice
    let frames = |s: f64| round_up(s * a.rate as f64 / a.hop as f64) as usize;
    let mut on: Vec<bool> = kind.iter().map(|&k| k != 0).collect();
    for (p, q) in runs(n, |k| kind[k] == 0 && !voiced[k]) {
        if p > 0 && q < n && kind[p - 1] != 0 && kind[q] != 0 && q - p <= frames(BRIDGE) {
            on[p..q].fill(true);
        }
    }
    let mut last = usize::MAX;
    let before: Vec<usize> = (0..n)
        .map(|k| {
            if voiced[k] {
                last = k;
            }
            last
        })
        .collect();
    let mut next = usize::MAX;
    let mut after = vec![usize::MAX; n];
    for k in (0..n).rev() {
        if voiced[k] {
            next = k;
        }
        after[k] = next;
    }
    // frames to the nearest voice on the left and on the right
    let left = |p: usize| if p > 0 && before[p - 1] != usize::MAX { p - before[p - 1] } else { usize::MAX };
    let right = |q: usize| if q < n && after[q] != usize::MAX { after[q] + 1 - q } else { usize::MAX };

    let mut out: Vec<Noise> = vec![];
    for (p, q) in runs(n, |k| on[k]) {
        let len = q - p;
        let (tl, tr) = (left(p) <= frames(TOUCH), right(q) <= frames(TOUCH));
        let long = len >= frames(LONG);
        let mut shape = kind[p..q].to_vec();
        for i in 1..len {
            if shape[i] == 0 {
                shape[i] = shape[i - 1];
            }
        }
        if len >= 5 {
            shape = (0..len)
                .map(|i| {
                    let r = i.saturating_sub(2)..(i + 3).min(len);
                    let s = shape[r.clone()].iter().filter(|&&v| v == SIBILANT).count();
                    if 2 * s > r.len() { SIBILANT } else { BREATH }
                })
                .collect();
        }
        // a long noise is a breath but for the "s" that touches the voice; a short one that touches it is a consonant
        let was = shape.clone();
        for (i, j) in runs(len, |i| was[i] == SIBILANT) {
            let edge = (i == 0 && tl) || (j == len && tr);
            shape[i..j].fill(if !long || edge { SIBILANT } else { BREATH });
        }
        for (i, j) in runs(len, |i| was[i] == BREATH) {
            shape[i..j].fill(if !long && (tl || tr) { SIBILANT } else { BREATH });
        }
        let was = shape.clone();
        let far = |i: usize, j: usize| left(p + i).min(right(p + j));
        for (i, j) in runs(len, |i| was[i] == SIBILANT) {
            if j - i < frames(MIN_HISS) {
                shape[i..j].fill(0);
            } else if far(i, j) > frames(HISS_FAR) {
                shape[i..j].fill(if long { BREATH } else { 0 });
            }
        }
        let was = shape.clone();
        for (i, j) in runs(len, |i| was[i] == BREATH) {
            if j - i < frames(MIN_AIR) || far(i, j) > frames(AIR_FAR) {
                shape[i..j].fill(0);
            }
        }
        for kind in [SIBILANT, BREATH] {
            for (i, j) in runs(len, |i| shape[i] == kind) {
                // frame k stands for the half hop on each side of it
                let edge = |k: usize| ((k * a.hop) as i64 - (a.hop / 2) as i64).clamp(0, x.len() as i64);
                let (s, e) = (edge(p + i), edge(p + j));
                if e > s {
                    out.push(Noise { start: s, len: e - s, kind: if kind == BREATH { "breath" } else { "sibilant" }.into(), gain: 0.0 });
                }
            }
        }
    }
    out.sort_by_key(|z| z.start);
    out
}
