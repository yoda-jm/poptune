//! Synthetic signals with a known pitch, and a pitch meter that shares nothing with the core's detector.
#![allow(dead_code)]
use std::f64::consts::PI;

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f64) as usize).min(n - 1)
    }
}
pub fn hz(m: f64) -> f64 {
    440.0 * 2f64.powf((m - 69.0) / 12.0)
}

pub const VOWEL: [(f64, f64); 3] = [(700.0, 110.0), (1220.0, 120.0), (2600.0, 160.0)];

/// A voice: harmonics of the pitch curve under the envelope of three formants, zero-phase at its pulses.
/// `f(t)` gives (MIDI, level 0..1); a level of 0 is silence.
pub fn voice(rate: f64, secs: f64, f: impl Fn(f64) -> (f64, f64)) -> Vec<f32> {
    let env = |x: f64| -> f64 {
        VOWEL.iter().map(|(c, b)| 1.0 / (1.0 + ((x - c) / b).powi(2)).sqrt()).sum::<f64>() / (1.0 + x / 800.0)
    };
    let n = (rate * secs) as usize;
    let mut ph = 0.0;
    (0..n)
        .map(|i| {
            let (m, l) = f(i as f64 / rate);
            let f0 = hz(m);
            ph += f0 / rate;
            if ph > 1.0 {
                ph -= 1.0;
            }
            if l == 0.0 {
                return 0.0;
            }
            let mut v = 0.0;
            let mut h = 1.0;
            while h * f0 < (rate * 0.45).min(9000.0) {
                v += env(h * f0) * (2.0 * PI * h * ph).cos();
                h += 1.0;
            }
            (0.12 * l * v * (f0 / 200.0).sqrt()) as f32
        })
        .collect()
}
pub fn sine(rate: f64, secs: f64, m: f64, a: f64) -> Vec<f32> {
    (0..(rate * secs) as usize).map(|i| (a * (2.0 * PI * hz(m) * i as f64 / rate).sin()) as f32).collect()
}
/// Noise with the slope of pink noise, at `db` RMS.
pub fn pink(n: usize, db: f64, seed: u64) -> Vec<f32> {
    let mut r = Rng(seed);
    let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
    let v: Vec<f64> = (0..n)
        .map(|_| {
            let w = r.next() * 2.0 - 1.0;
            a = 0.99765 * a + w * 0.0990460;
            b = 0.96300 * b + w * 0.2965164;
            c = 0.57000 * c + w * 1.0526913;
            a + b + c + w * 0.1848
        })
        .collect();
    let rms = (v.iter().map(|x| x * x).sum::<f64>() / n as f64).sqrt();
    let g = 10f64.powf(db / 20.0) / rms;
    v.iter().map(|x| (x * g) as f32).collect()
}
pub fn white(n: usize, db: f64, seed: u64) -> Vec<f32> {
    let mut r = Rng(seed);
    let g = 10f64.powf(db / 20.0) * 3f64.sqrt();
    (0..n).map(|_| ((r.next() * 2.0 - 1.0) * g) as f32).collect()
}

/// Notes with short edges: (start s, length s, MIDI).
pub fn melody(rate: f64, secs: f64, notes: &[(f64, f64, f64)]) -> Vec<f32> {
    voice(rate, secs, |t| {
        for &(s, l, m) in notes {
            if t >= s && t < s + l {
                let e = ((t - s).min(s + l - t) / 0.008).min(1.0);
                return (m, e);
            }
        }
        (60.0, 0.0)
    })
}

/// Pitch near `m` at sample `c`: the maximum of the harmonic comb energy, by a fine search. Slow and exact.
pub fn meter(x: &[f32], rate: f64, c: usize, m: f64, half: f64) -> f64 {
    let w = ((0.04 * rate) as usize).min(c).min(x.len() - c - 1);
    let sal = |m: f64| -> f64 {
        let f0 = hz(m);
        let mut s = 0.0;
        for h in 1..=8 {
            let f = f0 * h as f64;
            if f > 4500.0 {
                break;
            }
            let (mut re, mut im) = (0.0, 0.0);
            for i in 0..2 * w {
                let k = 0.5 - 0.5 * (PI * i as f64 / w as f64).cos();
                let a = 2.0 * PI * f * (i as f64 - w as f64) / rate;
                let v = x[c - w + i] as f64 * k;
                re += v * a.cos();
                im += v * a.sin();
            }
            s += re * re + im * im;
        }
        s
    };
    let (mut c0, mut r) = (m, half);
    for _ in 0..5 {
        let v: Vec<f64> = (-6..=6).map(|i| sal(c0 + r * i as f64 / 6.0)).collect();
        let i = (0..13).fold(0, |a, b| if v[b] > v[a] { b } else { a });
        c0 += r * (i as f64 - 6.0) / 6.0;
        r /= 4.0;
    }
    c0
}
pub fn rms_db(x: &[f32]) -> f64 {
    10.0 * (x.iter().map(|&v| v as f64 * v as f64).sum::<f64>() / x.len() as f64 + 1e-20).log10()
}
