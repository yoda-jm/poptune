//! Small signal tools: FFT, decimation, windowed-sinc reading, unit conversions.

use core::f64::consts::PI;

pub fn hz_to_midi(f: f64) -> f64 {
    69.0 + 12.0 * libm::log2(f / 440.0)
}
pub fn midi_to_hz(m: f64) -> f64 {
    440.0 * libm::exp2((m - 69.0) / 12.0)
}
/// Round to nearest, halves up (as JavaScript's Math.round).
pub fn round_up(x: f64) -> f64 {
    libm::floor(x + 0.5)
}
pub fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

/// Radix-2 complex FFT with cached tables.
pub struct Fft {
    n: usize,
    rev: Vec<u32>,
    cos: Vec<f64>,
    sin: Vec<f64>,
}
impl Fft {
    pub fn new(n: usize) -> Self {
        assert!(n.is_power_of_two() && n > 1);
        let bits = n.trailing_zeros();
        let rev = (0..n as u32).map(|i| i.reverse_bits() >> (32 - bits)).collect();
        let w = |i: usize| 2.0 * PI * i as f64 / n as f64;
        Fft {
            n,
            rev,
            cos: (0..n / 2).map(|i| libm::cos(w(i))).collect(),
            sin: (0..n / 2).map(|i| libm::sin(w(i))).collect(),
        }
    }
    pub fn run(&self, re: &mut [f64], im: &mut [f64], inverse: bool) {
        let n = self.n;
        for i in 0..n {
            let j = self.rev[i] as usize;
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let sg = if inverse { 1.0 } else { -1.0 };
        let mut len = 2;
        while len <= n {
            let half = len / 2;
            let step = n / len;
            let mut i = 0;
            while i < n {
                for k in 0..half {
                    let (cr, ci) = (self.cos[k * step], sg * self.sin[k * step]);
                    let (p, q) = (i + k, i + k + half);
                    let tr = re[q] * cr - im[q] * ci;
                    let ti = re[q] * ci + im[q] * cr;
                    re[q] = re[p] - tr;
                    im[q] = im[p] - ti;
                    re[p] += tr;
                    im[p] += ti;
                }
                i += len;
            }
            len *= 2;
        }
        if inverse {
            let s = 1.0 / n as f64;
            for v in re.iter_mut().chain(im.iter_mut()) {
                *v *= s;
            }
        }
    }
}

/// Decimate by an integer factor after a windowed-sinc low-pass.
pub fn decimate(x: &[f32], factor: usize) -> Vec<f64> {
    if factor <= 1 {
        return x.iter().map(|&v| v as f64).collect();
    }
    let taps = 16 * factor + 1;
    let mid = (taps - 1) / 2;
    let fc = 0.45 / factor as f64;
    let mut h: Vec<f64> = (0..taps)
        .map(|i| {
            let t = i as f64 - mid as f64;
            let s = if t == 0.0 { 2.0 * fc } else { libm::sin(2.0 * PI * fc * t) / (PI * t) };
            s * (0.54 - 0.46 * libm::cos(2.0 * PI * i as f64 / (taps - 1) as f64))
        })
        .collect();
    let sum: f64 = h.iter().sum();
    h.iter_mut().for_each(|v| *v /= sum);
    (0..x.len() / factor)
        .map(|o| {
            let c = (o * factor) as isize - mid as isize;
            let i0 = (-c).max(0) as usize;
            let i1 = (x.len() as isize - c).clamp(0, taps as isize) as usize;
            let mut acc = 0.0;
            for i in i0..i1 {
                acc += x[(c + i as isize) as usize] as f64 * h[i];
            }
            acc
        })
        .collect()
}

/// Reads a signal between its samples: Hann-windowed sinc, 16 zero crossings each side.
pub struct Reader {
    table: Vec<f64>,
}
const HALF: usize = 16;
const PHASES: usize = 512;
impl Default for Reader {
    fn default() -> Self {
        let n = HALF * PHASES;
        let table = (0..=n + 1)
            .map(|i| {
                let t = i as f64 / PHASES as f64;
                if i == 0 {
                    1.0
                } else if i >= n {
                    0.0
                } else {
                    libm::sin(PI * t) / (PI * t) * 0.5 * (1.0 + libm::cos(PI * t / HALF as f64))
                }
            })
            .collect();
        Reader { table }
    }
}
impl Reader {
    fn kernel(&self, t: f64) -> f64 {
        let a = t.abs() * PHASES as f64;
        let i = a as usize;
        if i >= HALF * PHASES {
            return 0.0;
        }
        let f = a - i as f64;
        self.table[i] + f * (self.table[i + 1] - self.table[i])
    }
    /// Value at `pos`. `step` is the reading speed: above 1 the kernel is widened, against aliasing.
    pub fn at(&self, x: &[f32], pos: f64, step: f64) -> f64 {
        let base = libm::floor(pos);
        let frac = pos - base;
        if step <= 1.0 {
            let b = base as isize;
            if frac == 0.0 {
                return if b >= 0 && (b as usize) < x.len() { x[b as usize] as f64 } else { 0.0 };
            }
            // the 32 taps share one table phase: read the table with a constant stride
            let u = frac * PHASES as f64;
            let ui = u as usize;
            let uf = u - ui as f64;
            let mut acc = 0.0;
            for j in 0..HALF {
                let l = b - j as isize;
                let r = b + 1 + j as isize;
                if l >= 0 && (l as usize) < x.len() {
                    let i = ui + j * PHASES;
                    acc += x[l as usize] as f64 * (self.table[i] + uf * (self.table[i + 1] - self.table[i]));
                }
                if r >= 0 && (r as usize) < x.len() {
                    let i = (j + 1) * PHASES - ui;
                    // distance (j + 1) - frac
                    let hi = self.table[i];
                    let lo = self.table[i - 1];
                    acc += x[r as usize] as f64 * (hi + uf * (lo - hi));
                }
            }
            return acc;
        }
        let fc = 1.0 / step;
        let w = (HALF as f64 * step) as isize + 1;
        let b = base as isize;
        let mut acc = 0.0;
        for i in (b - w).max(0)..=(b + w).min(x.len() as isize - 1) {
            acc += x[i as usize] as f64 * self.kernel((i as f64 - pos) * fc);
        }
        acc * fc
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fft_round_trip() {
        let n = 64;
        let f = Fft::new(n);
        let src: Vec<f64> = (0..n).map(|i| ((i * 37) % 17) as f64 - 8.0).collect();
        let (mut re, mut im) = (src.clone(), vec![0.0; n]);
        f.run(&mut re, &mut im, false);
        f.run(&mut re, &mut im, true);
        assert!(re.iter().zip(&src).all(|(a, b)| (a - b).abs() < 1e-12));
    }
    #[test]
    fn reader_is_exact_on_samples_and_close_between() {
        let w = 2.0 * PI * 1000.0 / 44100.0;
        let x: Vec<f32> = (0..400).map(|i| libm::sin(w * i as f64) as f32).collect();
        let r = Reader::default();
        assert_eq!(r.at(&x, 100.0, 1.0), x[100] as f64);
        for p in [150.25, 200.5, 233.9] {
            assert!((r.at(&x, p, 1.0) - libm::sin(w * p)).abs() < 1e-4, "{p}");
            assert!((r.at(&x, p, 1.3) - libm::sin(w * p)).abs() < 3e-3, "{p} wide");
        }
    }
}
