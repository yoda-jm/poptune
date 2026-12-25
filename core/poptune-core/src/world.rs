//! The second renderer (docs/spec.md 5.6b): the voice is taken apart into a spectral envelope and a share of
//! breath, and sung again at the new pitch.
//!
//! The analysis is CheapTrick (envelope) and D4C (aperiodicity), the synthesis is WORLD's, rewritten from
//! M. Morise's C++ (https://github.com/mmorise/World, Copyright (c) 2010 M. Morise, modified BSD licence:
//! see LICENSE-WORLD.txt). What differs here: the analysis sits on the voice's own periods instead of a 5 ms
//! grid, its pitch comes from their spacing, the noise is seeded by the place of each pulse, and both parts
//! are kept as finished spectra. So a pulse depends on nothing but itself, and any range can be rendered alone.

use crate::dsp::Fft;
use core::f64::consts::PI;
use std::collections::{HashMap, VecDeque};

const FREE: f64 = 1e-12;
/// Aperiodicity is estimated every 3 kHz, up to 15.
const BAND: f64 = 3000.0;
/// Memory for finished spectra, in values (f32).
const KEPT: usize = 16 << 20;

/// What one period of the source sounds like: its voiced and its breathy part, minimum phase, bins 0..=n/2.
struct Voice {
    n: usize,
    /// re, im of the voiced part, re, im of the breath
    s: Vec<[f32; 4]>,
    /// false where the sound turns out to be all breath
    voiced: bool,
}

#[derive(Default)]
pub struct World {
    ffts: HashMap<usize, Fft>,
    kept: HashMap<(usize, u64), Voice>,
    order: VecDeque<(usize, u64)>,
    held: usize,
}

struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Rng {
        // splitmix64, so neighbouring seeds give unrelated noise
        let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Rng((z ^ (z >> 31)) | 1)
    }
    /// Nearly Gaussian, mean 0, variance 1: twelve uniform draws, as in WORLD.
    fn normal(&mut self) -> f64 {
        let mut s = 0u64;
        for _ in 0..4 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            // three draws of 21 bits
            s += (self.0 & 0x1F_FFFF) + ((self.0 >> 21) & 0x1F_FFFF) + (self.0 >> 43);
        }
        s as f64 / (1u64 << 21) as f64 - 6.0
    }
}

fn round(x: f64) -> isize {
    libm::floor(x + 0.5) as isize
}

/// The source around `pos` under a window of `ratio` periods, without its mean.
fn windowed(x: &[f32], pos: f64, f0: f64, rate: f64, ratio: f64, blackman: bool, out: &mut [f64]) -> usize {
    let half = round(ratio * rate / f0 / 2.0);
    let c = round(pos);
    let len = (2 * half + 1) as usize;
    let (mut a, mut b) = (0.0, 0.0);
    let w = |i: usize| {
        let p = libm::cos(PI * 2.0 * (i as isize - half) as f64 / ratio / rate * f0);
        // cos 2p = 2 cos^2 p - 1
        if blackman { 0.42 + 0.5 * p + 0.08 * (2.0 * p * p - 1.0) } else { 0.5 + 0.5 * p }
    };
    let win: Vec<f64> = (0..len).map(w).collect();
    for i in 0..len {
        let k = (c + i as isize - half).clamp(0, x.len() as isize - 1) as usize;
        out[i] = x[k] as f64 * win[i];
        a += out[i];
        b += win[i];
    }
    for i in 0..len {
        out[i] -= win[i] * a / b;
    }
    out[len..].fill(0.0);
    len
}

/// Two real signals in one transform: `f(k, X, Y)` for bins 0..=n/2.
fn pair(fft: &Fft, re: &mut [f64], im: &mut [f64], mut f: impl FnMut(usize, (f64, f64), (f64, f64))) {
    fft.run(re, im, false);
    let n = re.len();
    for k in 0..=n / 2 {
        let j = (n - k) % n;
        f(
            k,
            (0.5 * (re[k] + re[j]), 0.5 * (im[k] - im[j])),
            (0.5 * (im[k] + im[j]), 0.5 * (re[j] - re[k])),
        );
    }
}

/// What lies below the pitch is folded back from above it: a voice has no level of its own there.
fn fill_below(p: &mut [f64], f0: f64, df: f64) {
    let u = f0 / df;
    let add: Vec<f64> = (0..=u as usize)
        .map(|i| {
            let q = u - i as f64;
            let b = q as usize;
            p[b] + (q - b as f64) * (p[b + 1] - p[b])
        })
        .collect();
    for (v, a) in p.iter_mut().zip(add) {
        *v += a;
    }
}

/// Mean over `width` Hz around each bin, the spectrum being mirrored at both ends.
fn smoothed(p: &[f64], width: f64, df: f64) -> Vec<f64> {
    let h = p.len() - 1;
    let edge = (width / df) as usize + 1;
    let at = |i: usize| {
        let i = i as isize - edge as isize;
        let i = i.unsigned_abs();
        p[if i > h { 2 * h - i } else { i }]
    };
    let mut sum = 0.0;
    let run: Vec<f64> = (0..=h + 2 * edge)
        .map(|i| {
            sum += at(i) * df;
            sum
        })
        .collect();
    let read = |q: f64| {
        let b = q as usize;
        run[b] + (q - b as f64) * (run[(b + 1).min(run.len() - 1)] - run[b])
    };
    let (c, r) = (edge as f64 - 0.5, 0.5 * width / df);
    (0..=h).map(|i| (read(i as f64 + c + r) - read(i as f64 + c - r)) / width).collect()
}

/// Envelope (power) and aperiodicity (0..1) of the voice around `pos`, bins 0..=n/2.
fn analyse(x: &[f32], pos: f64, f0: f64, rate: f64, n: usize, fft: &Fft) -> (Vec<f64>, Vec<f64>, bool) {
    let (h, df) = (n / 2, rate / n as f64);
    let (mut re, mut im) = (vec![0.0; n], vec![0.0; n]);
    let power = |v: (f64, f64)| v.0 * v.0 + v.1 * v.1;

    // CheapTrick, together with D4C's own power spectrum
    windowed(x, pos, f0, rate, 3.0, false, &mut re);
    let half = round(1.5 * rate / f0);
    let norm: f64 = (-half..=half).map(|i| 0.5 + 0.5 * libm::cos(PI * i as f64 / 1.5 / rate * f0)).map(|w| w * w).sum();
    windowed(x, pos, f0, rate, 4.0, false, &mut im);
    let (mut p, mut p4) = (vec![0.0; h + 1], vec![0.0; h + 1]);
    pair(fft, &mut re, &mut im, |k, a, b| {
        p[k] = power(a) / norm;
        p4[k] = power(b);
    });
    fill_below(&mut p, f0, df);
    let p = smoothed(&p, f0 * 2.0 / 3.0, df);
    for k in 0..=h {
        re[k] = libm::log(p[k].max(0.0) + 1e-16);
        im[k] = 0.0;
    }
    for k in 1..h {
        re[n - k] = re[k];
        im[n - k] = 0.0;
    }
    fft.run(&mut re, &mut im, false);
    for k in 0..=h {
        let q = PI * f0 * k as f64 / rate;
        let s = libm::sin(q);
        // the lifter: sin(q)/q, and 1.3 - 0.3 cos 2q to give back what the smoothing took
        let l = if k == 0 { 1.0 } else { s / q * (1.3 - 0.3 * (1.0 - 2.0 * s * s)) };
        re[k] *= l;
        im[k] = 0.0;
        if k > 0 && k < h {
            re[n - k] = re[k];
            im[n - k] = 0.0;
        }
    }
    fft.run(&mut re, &mut im, true);
    let env: Vec<f64> = re[..=h].iter().map(|&v| libm::exp(v)).collect();

    // D4C: is there a voice at all? The share of the power below 4 kHz.
    windowed(x, pos, f0, rate, 3.0, true, &mut re);
    im.fill(0.0);
    fft.run(&mut re, &mut im, false);
    let bin = |f: f64| (libm::ceil(f / df) as usize).min(h);
    let total = |a: usize, b: usize| (a..=b).map(|k| re[k] * re[k] + im[k] * im[k]).sum::<f64>();
    let low = total(bin(100.0) + 1, bin(4000.0));
    if low <= 0.85 * (low + total(bin(4000.0) + 1, bin(7900.0))) {
        return (env, vec![1.0 - FREE; h + 1], false);
    }
    // group delay from the energy centroid, a quarter of a period on each side
    let mut cen = vec![0.0; h + 1];
    for side in [-0.25, 0.25] {
        windowed(x, pos + side * rate / f0, f0, rate, 4.0, true, &mut re);
        let e = re.iter().map(|v| v * v).sum::<f64>().max(1e-30);
        for i in 0..n {
            im[i] = re[i] * (i + 1) as f64;
        }
        pair(fft, &mut re, &mut im, |k, a, b| cen[k] += (a.0 * b.0 + a.1 * b.1) / e);
    }
    fill_below(&mut cen, f0, df);
    fill_below(&mut p4, f0, df);
    let p4 = smoothed(&p4, f0, df);
    // the centroid was taken on a window of unit energy, the power was not: only the shape of the delay matters
    let delay: Vec<f64> = cen.iter().zip(&p4).map(|(c, p)| c / (p + 1e-30)).collect();
    let delay = smoothed(&delay, f0 / 2.0, df);
    let slow = smoothed(&delay, f0, df);
    let delay: Vec<f64> = delay.iter().zip(&slow).map(|(a, b)| a - b).collect();

    // how much of the delay's variation is not a few clean lines, band by band
    let side = (BAND / df) as usize;
    let len = 2 * side + 1;
    let nuttall: Vec<f64> = (0..len)
        .map(|i| {
            let t = 2.0 * PI * i as f64 / (len - 1) as f64;
            0.355768 - 0.487396 * libm::cos(t) + 0.144232 * libm::cos(2.0 * t) - 0.012604 * libm::cos(3.0 * t)
        })
        .collect();
    let lines = round(n as f64 * 8.0 / len as f64) as usize + 1;
    let bands = ((rate / 2.0 - BAND).min(15000.0) / BAND) as usize;
    let mut coarse = vec![-60.0];
    let mut one = |p: &[f64]| {
        // all but the strongest lines
        let mut top: Vec<f64> = Vec::with_capacity(lines + 1);
        let mut sum = 0.0;
        for &v in p {
            sum += v;
            if top.len() < lines || v > top[lines - 1] {
                let i = top.partition_point(|&t| t >= v);
                top.insert(i, v);
                top.truncate(lines);
            }
        }
        let rest = (1.0 - top.iter().sum::<f64>() / sum.max(1e-300)).max(1e-9);
        coarse.push((10.0 * libm::log10(rest) + (f0 - 100.0) / 50.0).min(0.0));
    };
    for i in (0..bands).step_by(2) {
        re.fill(0.0);
        im.fill(0.0);
        for (b, to) in [(i, &mut re), (i + 1, &mut im)] {
            if b < bands {
                let c = (BAND * (b + 1) as f64 / df) as usize;
                for (j, w) in nuttall.iter().enumerate() {
                    to[j] = delay[(c + j - side).min(h)] * w;
                }
            }
        }
        let (mut a, mut b) = (vec![0.0; h + 1], vec![0.0; h + 1]);
        pair(fft, &mut re, &mut im, |k, u, v| {
            a[k] = power(u);
            b[k] = power(v);
        });
        one(&a);
        if i + 1 < bands {
            one(&b);
        }
    }
    coarse.push(0.0);
    let ap = (0..=h)
        .map(|k| {
            let f = k as f64 * df;
            let b = ((f / BAND) as usize).min(bands);
            let (f0, f1) = (b as f64 * BAND, if b < bands { (b + 1) as f64 * BAND } else { rate / 2.0 });
            let d = coarse[b] + (f - f0) / (f1 - f0) * (coarse[b + 1] - coarse[b]);
            libm::exp10(d / 20.0).clamp(0.001, 1.0 - FREE)
        })
        .collect();
    (env, ap, true)
}

/// The two parts as minimum-phase spectra. `step` above 1 moves the formants up.
fn voice(x: &[f32], pos: f64, f0: f64, rate: f64, step: f64, n: usize, fft: &Fft) -> Voice {
    let (env, ap, voiced) = analyse(x, pos, f0, rate, n, fft);
    let h = n / 2;
    let (mut re, mut im) = (vec![0.0; n], vec![0.0; n]);
    let read = |v: &[f64], k: usize| {
        if step == 1.0 {
            return v[k];
        }
        let q = (k as f64 / step).min(h as f64);
        let b = (q as usize).min(h - 1);
        v[b] + (q - b as f64) * (v[b + 1] - v[b])
    };
    for k in 0..=h {
        let (e, a) = (read(&env, k), read(&ap, k));
        re[k] = 0.5 * libm::log(e * (1.0 - a * a) + FREE * 1e-4);
        im[k] = 0.5 * libm::log(e * a * a + 1e-300);
        if k > 0 && k < h {
            re[n - k] = re[k];
            im[n - k] = im[k];
        }
    }
    // both cepstra are real: one transform; folding them forward in time gives the minimum phase
    fft.run(&mut re, &mut im, true);
    for k in 1..h {
        re[k] *= 2.0;
        im[k] *= 2.0;
        re[n - k] = 0.0;
        im[n - k] = 0.0;
    }
    let mut s = vec![[0.0f32; 4]; h + 1];
    pair(fft, &mut re, &mut im, |k, a, b| {
        let polar = |v: (f64, f64)| {
            let m = libm::exp(v.0);
            (m * libm::cos(v.1), m * libm::sin(v.1))
        };
        let (a, b) = (polar(a), polar(b));
        s[k] = [a.0 as f32, a.1 as f32, b.0 as f32, b.1 as f32];
    });
    if voiced {
        // no level at 0 Hz: a Hann hump of the same area is taken off, three bins wide
        let dc = s[0][0];
        s[0][0] = 0.0;
        s[0][1] = 0.0;
        s[1][0] -= 0.5 * dc;
    } else {
        s.iter_mut().for_each(|v| (v[0], v[1]) = (0.0, 0.0));
    }
    Voice { n, s, voiced }
}

/// A pulse to add to the output.
pub struct Pulse {
    /// where it sounds
    pub s: f64,
    /// samples until the next one: the breath fills them
    pub gap: usize,
    /// source mark, its place and the period around it
    pub mark: usize,
    pub pos: f64,
    pub period: f64,
    pub step: f64,
}

/// How long a pulse may ring.
pub fn ring(rate: f64) -> usize {
    if rate > 50000.0 { 4096 } else { 2048 }
}

impl World {
    /// Adds the pulse to `out`, whose first sample is output sample `a`.
    pub fn add(&mut self, x: &[f32], rate: f64, p: &Pulse, out: &mut [f64], a: usize) {
        let f0 = (rate / p.period).clamp(40.0, 2000.0);
        let mut n = 2 * ring(rate) / 2;
        while (n as f64) < 4.0 * rate / f0 + 8.0 {
            n *= 2;
        }
        let at = round(p.s);
        let len = (n / 2).min(ring(rate));
        if at + len as isize <= a as isize || at - 32 >= (a + out.len()) as isize {
            return;
        }
        let fft = self.ffts.entry(n).or_insert_with(|| Fft::new(n));
        let key = (p.mark, p.step.to_bits());
        if !self.kept.contains_key(&key) {
            let v = voice(x, p.pos, f0, rate, p.step, n, fft);
            self.held += 4 * v.s.len();
            self.kept.insert(key, v);
            self.order.push_back(key);
            while self.held > KEPT && self.order.len() > 1 {
                let old = self.order.pop_front().unwrap();
                self.held -= 4 * self.kept.remove(&old).unwrap().s.len();
            }
        }
        let v = &self.kept[&key];
        debug_assert!(v.n == n);
        let (mut re, mut im) = (vec![0.0; n], vec![0.0; n]);
        // the breath: white noise from this pulse to the next
        let gap = p.gap.clamp(1, n / 4);
        let mut r = Rng::new(p.s.to_bits() ^ p.mark as u64);
        re[..gap].iter_mut().for_each(|v| *v = r.normal());
        let mean = re[..gap].iter().sum::<f64>() / gap as f64;
        re[..gap].iter_mut().for_each(|v| *v -= mean);
        fft.run(&mut re, &mut im, false);
        // the pulse, moved by the fraction of a sample
        let level = if v.voiced { libm::sqrt(gap as f64) } else { 0.0 };
        let turn = -2.0 * PI * (p.s - at as f64) / n as f64;
        let (tc, ts) = (libm::cos(turn), libm::sin(turn));
        let (mut c, mut s) = (level, 0.0);
        for (k, q) in v.s.iter().enumerate() {
            let [pr, pi, br, bi] = q.map(|v| v as f64);
            let (nr, ni) = (re[k], im[k]);
            re[k] = pr * c - pi * s + br * nr - bi * ni;
            im[k] = pr * s + pi * c + br * ni + bi * nr;
            if k > 0 && k < n / 2 {
                re[n - k] = re[k];
                im[n - k] = -im[k];
            }
            (c, s) = (c * tc - s * ts, c * ts + s * tc);
        }
        im[0] = 0.0;
        im[n / 2] = 0.0;
        fft.run(&mut re, &mut im, true);
        let tail = len / 4;
        for k in -32..len as isize {
            let t = at + k - a as isize;
            if t < 0 || t >= out.len() as isize {
                continue;
            }
            let v = re[k.rem_euclid(n as isize) as usize];
            let left = len as isize - k;
            let w = if left < tail as isize { left as f64 / tail as f64 } else { 1.0 };
            out[t as usize] += v * w;
        }
    }
}
