//! The pitch the notes ask for (docs/spec.md 5.2 to 5.5), sampled on output frames.

use crate::model::{Analysis, Note, Project};
use crate::timemap::TimeMap;
use core::f64::consts::PI;

/// Averaging window that separates the slow part of a note from its vibrato, seconds. A Hann window of
/// 1/3 s cancels 6 Hz.
pub const SLOW: f64 = 1.0 / 3.0;
/// Half-length of the passage between two notes a singer barely moves between, seconds.
const TRANSITION: f64 = 0.030;
/// A passage that follows the singer's own glide reaches this far into each note, seconds, and the last
/// `SETTLE` of it brings the weight to its end value.
const GLIDE: f64 = 0.100;
const SETTLE: f64 = 0.040;
/// The glide leads the passage from `GLIDE_FROM` semitones between the two notes, fully from `GLIDE_FULL`.
const GLIDE_FROM: f64 = 0.3;
const GLIDE_FULL: f64 = 1.1;
/// The correction trails the voice a little, as measured on Logic's renders, seconds.
const LAG: f64 = 0.010;
/// Notes further apart than this do not glide into each other.
const APART: f64 = 0.200;
const FORMANT_UNIT: f64 = 0.06;

/// The fast part (vibrato) of the detected curve inside a note, on source frames `k0..`.
pub struct Vibrato {
    k0: usize,
    v: Vec<f64>,
}
impl Vibrato {
    pub fn new(a: &Analysis, n: &Note) -> Vibrato {
        let hop = a.hop as f64;
        let last = a.frames.len() - 1;
        let k0 = (libm::ceil(n.src0() as f64 / hop) as usize).min(last);
        let k1 = ((n.src1() as f64 / hop) as usize).clamp(k0, last);
        let c: Vec<f64> = (k0..=k1).map(|k| if a.frames[k].voiced { a.frames[k].midi } else { n.pitch }).collect();
        let half = (SLOW * 50.0) as isize;
        let w: Vec<f64> = (0..=half).map(|i| 0.5 + 0.5 * libm::cos(PI * i as f64 / (SLOW * 50.0))).collect();
        let len = c.len() as isize;
        let v = (0..len)
            .map(|i| {
                // the window stays symmetrical near the ends, so a scoop is not read as vibrato
                let r = half.min(i.max(1)).min((len - 1 - i).max(1));
                let (mut s, mut t) = (0.0, 0.0);
                for d in -r..=r {
                    let j = i + d;
                    if j >= 0 && j < len {
                        s += w[d.unsigned_abs()] * c[j as usize];
                        t += w[d.unsigned_abs()];
                    }
                }
                c[i as usize] - s / t
            })
            .collect();
        Vibrato { k0, v }
    }
    pub fn at(&self, frame: f64) -> f64 {
        let p = (frame - self.k0 as f64).clamp(0.0, (self.v.len() - 1) as f64);
        let i = p as usize;
        let b = self.v[(i + 1).min(self.v.len() - 1)];
        self.v[i] + (p - i as f64) * (b - self.v[i])
    }
}

/// Curves on output frames (one per hop).
pub struct Curves {
    pub hop: f64,
    /// pitch change, semitones
    pub offset: Vec<f64>,
    /// formant change, semitones
    pub formant: Vec<f64>,
}
impl Curves {
    fn read(&self, v: &[f64], t: f64) -> f64 {
        let p = (t / self.hop).clamp(0.0, (v.len() - 1) as f64);
        let i = p as usize;
        let b = v[(i + 1).min(v.len() - 1)];
        v[i] + (p - i as f64) * (b - v[i])
    }
    pub fn offset(&self, t: f64) -> f64 {
        self.read(&self.offset, t)
    }
    pub fn formant(&self, t: f64) -> f64 {
        self.read(&self.formant, t)
    }
}

fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Offset of note `n` at output time `t`; outside the note, its value at the edge.
pub fn note_offset(a: &Analysis, n: &Note, vib: Option<&Vibrato>, map: &TimeMap, t: f64) -> f64 {
    let t = t.clamp(n.start as f64, n.end() as f64);
    let x = (t - n.start as f64) / n.len.max(1) as f64;
    let ramp = |x: f64| 0.5 * (1.0 + libm::cos(PI * (2.0 * x).min(1.0)));
    let mut o = n.offset() + n.drift_in as f64 / 100.0 * ramp(x) + n.drift_out as f64 / 100.0 * ramp(1.0 - x);
    if let (Some(v), true) = (vib, n.vibrato != 100) {
        o += (n.vibrato as f64 / 100.0 - 1.0) * v.at(map.src(t) / a.hop as f64);
    }
    o
}

/// The passage from a note to the next: the share of the second note on output frames `k0..`.
///
/// The correction goes along with the singer's glide: when the voice is a third of the way from one note
/// to the other, so is the correction. The glide keeps its shape, only its ends move. This is what Logic's
/// renders show (docs/spec.md 9.6c). Between two notes of nearly the same pitch there is no glide to
/// follow, and the passage is a plain crossfade.
struct Passage {
    k0: usize,
    w: Vec<f64>,
}
impl Passage {
    fn new(a: &Analysis, n: &Note, m: &Note, map: &TimeMap) -> Option<Passage> {
        let (hop, rate) = (a.hop as f64, a.rate as f64);
        let (e, s) = (n.end() as f64, m.start as f64);
        if s - e > APART * rate {
            return None;
        }
        // never past the middle of a note: each instant belongs to one passage at most
        let reach = |d: f64, n: &Note| (d * rate).min(n.len as f64 / 2.0);
        let (l, r) = (reach(GLIDE, n), reach(GLIDE, m));
        let k0 = libm::ceil((e - l).max(0.0) / hop) as usize;
        let k1 = (((s + r) / hop) as usize).min(a.frames.len() - 1);
        if k1 <= k0 {
            return None;
        }
        let step = m.pitch - n.pitch;
        let lead = ((step.abs() - GLIDE_FROM) / (GLIDE_FULL - GLIDE_FROM)).clamp(0.0, 1.0);
        let mid = (e + s) / 2.0;
        let len = k1 - k0 + 1;
        let c = ((mid / hop + 0.5) as usize).clamp(k0, k1) - k0;
        let mut g = vec![0.0; len];
        if lead > 0.0 {
            // how far the voice is on its way; a straight line where it is silent
            let mut last: Option<usize> = None;
            for i in 0..len {
                let u = map.src((k0 + i) as f64 * hop - LAG * rate) / hop;
                let Some(v) = sung(a, u) else { continue };
                g[i] = ((v - n.pitch) / step).clamp(0.0, 1.0);
                let (from, base) = last.map_or((0, 0.0), |q| (q + 1, g[q]));
                for q in from..i {
                    g[q] = base + (g[i] - base) * (q + 1 - from) as f64 / (i + 1 - from) as f64;
                }
                last = Some(i);
            }
            let (from, base) = last.map_or((0, 0.0), |q| (q + 1, g[q]));
            for q in from..len {
                g[q] = base + (1.0 - base) * (q + 1 - from) as f64 / (len - from) as f64;
            }
            // a scoop or a vibrato beside the glide does not bring the other note back
            for i in c + 1..len {
                g[i] = g[i].max(g[i - 1]);
            }
            for i in (0..c).rev() {
                g[i] = g[i].min(g[i + 1]);
            }
        }
        let (hl, hr) = (reach(TRANSITION, n).min(l / 2.0), reach(TRANSITION, m).min(r / 2.0));
        let (sl, sr) = ((SETTLE * rate).min(l / 2.0), (SETTLE * rate).min(r / 2.0));
        let w = (0..len)
            .map(|i| {
                let t = (k0 + i) as f64 * hop;
                let fade = smooth((t - LAG * rate - (e - hl)) / (s - e + hl + hr));
                let v = g[i].min(smooth((t - (e - l)) / sl)).max(1.0 - smooth((s + r - t) / sr));
                lead * v + (1.0 - lead) * fade
            })
            .collect();
        Some(Passage { k0, w })
    }
}

/// The pitch of the voice at a source frame (fractional).
fn sung(a: &Analysis, u: f64) -> Option<f64> {
    let last = a.frames.len() - 1;
    let i = (u.max(0.0) as usize).min(last);
    let (f, g) = (a.frames[i], a.frames[(i + 1).min(last)]);
    match (f.voiced, g.voiced) {
        (true, true) => Some(f.midi + (u - i as f64).clamp(0.0, 1.0) * (g.midi - f.midi)),
        (true, false) => Some(f.midi),
        _ => None,
    }
}

/// The weights of the notes on output frame `k`: (note, weight), at most two; they sum to 1 or less.
/// `passages[i]` goes from note i to note i + 1.
fn weights(notes: &[Note], passages: &[Option<Passage>], k: usize, t: f64, rate: f64) -> [(usize, f64); 2] {
    let none = [(0, 0.0), (0, 0.0)];
    if notes.is_empty() {
        return none;
    }
    let j = notes.partition_point(|n| (n.start as f64) <= t);
    let single = |i: usize, w: f64| [(i, w), (0, 0.0)];
    // fades of a note towards nothing: held 50 ms outside, gone after 100
    let fade = |d: f64| 1.0 - smooth((d / rate - 0.05) / 0.05);
    let between = |i: usize| -> Option<[(usize, f64); 2]> {
        let p = passages.get(i)?.as_ref()?;
        let w = *p.w.get(k.checked_sub(p.k0)?)?;
        Some([(i, 1.0 - w), (i + 1, w)])
    };
    if j == 0 {
        return single(0, fade(notes[0].start as f64 - t));
    }
    let i = j - 1;
    if let Some(w) = i.checked_sub(1).and_then(between).or_else(|| between(i)) {
        return w;
    }
    let past = t - notes[i].end() as f64;
    if past <= 0.0 {
        return single(i, 1.0);
    }
    let mut r = single(i, fade(past));
    if j < notes.len() {
        r[1] = (j, fade(notes[j].start as f64 - t));
    }
    r
}

pub fn curves(a: &Analysis, p: &Project, map: &TimeMap) -> Curves {
    let hop = a.hop as f64;
    let rate = a.rate as f64;
    let vib: Vec<Option<Vibrato>> =
        p.notes.iter().map(|n| (n.vibrato != 100).then(|| Vibrato::new(a, n))).collect();
    let passages: Vec<_> = p.notes.windows(2).map(|n| Passage::new(a, &n[0], &n[1], map)).collect();
    let mut offset = Vec::with_capacity(a.frames.len());
    let mut formant = Vec::with_capacity(a.frames.len());
    for k in 0..a.frames.len() {
        let t = k as f64 * hop;
        let (mut o, mut f) = (0.0, 0.0);
        for (i, w) in weights(&p.notes, &passages, k, t, rate) {
            if w > 0.0 {
                let n = &p.notes[i];
                o += w * note_offset(a, n, vib[i].as_ref(), map, t);
                f += w * n.formant as f64;
            }
        }
        offset.push(o.clamp(-24.0, 24.0));
        formant.push(FORMANT_UNIT * (p.track.formant_shift as f64 + f) + p.track.formant_track * o);
    }
    Curves { hop, offset, formant }
}

/// The curve to draw: new pitch on each output frame, None where nothing is sung.
pub fn drawn(a: &Analysis, map: &TimeMap, c: &Curves) -> Vec<Option<f64>> {
    (0..a.frames.len())
        .map(|k| {
            let u = map.src(k as f64 * c.hop) / c.hop;
            Some(sung(a, u)? + c.offset[k])
        })
        .collect()
}
