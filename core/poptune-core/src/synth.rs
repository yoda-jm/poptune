//! The renderer: pitch-synchronous overlap-add (docs/engines.md 4.2, docs/spec.md 5.6).
//!
//! The source is cut at its marks into grains (a Hann window reaching the marks on each side). A plan lists
//! the grains of the whole output; any range can then be synthesised from the plan alone, which is why a
//! range gives the same samples as a full render. Grains left where they were are copied, not computed.

use crate::curve::Curves;
use crate::dsp::Reader;
use crate::model::Project;
use crate::psola::Prepared;
use crate::timemap::TimeMap;
use crate::world::{Pulse, World};
use core::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grain {
    /// centre in the output
    pub s: f64,
    /// source mark
    pub mark: usize,
    pub left: f64,
    pub right: f64,
    /// reading speed: above 1 moves the formants up
    pub step: f64,
    pub flip: bool,
    /// at its place in the source, untouched
    pub exact: bool,
    /// sung again by the voice model instead of being copied
    pub world: bool,
}

pub struct Plan {
    pub grains: Vec<Grain>,
    /// voiced stretches given to the voice model: first and last grain
    pub runs: Vec<(usize, usize)>,
}

pub fn plan(prep: &Prepared, map: &TimeMap, c: &Curves, always: bool, world: bool) -> Plan {
    let m = &prep.marks;
    let last = m.len() - 1;
    let end = m[last].pos;
    let mut g: Vec<Grain> = Vec::with_capacity(m.len() + m.len() / 4);
    let step_at = |t: f64, voiced: bool| {
        let f = c.formant(t);
        if f.abs() < 1e-9 || !(voiced || always) {
            1.0
        } else {
            libm::exp2(f / 12.0)
        }
    };
    let mut push = |s: f64, j: usize| {
        let step = step_at(s, m[j].voiced);
        let repeated = g.last().is_some_and(|p| p.mark == j && !p.flip) && !m[j].voiced;
        let exact = s == m[j].pos && step == 1.0 && !repeated && c.offset(s).abs() < 1e-9;
        g.push(Grain { s, mark: j, left: 0.0, right: 0.0, step, flip: repeated, exact, world: false });
    };
    let mut j = 0;
    let mut s = 0.0;
    push(s, j);
    // the mark nearest to source time u, from j on
    let nearest = |j: usize, u: f64| {
        let mut j = j;
        while j < last && (m[j + 1].pos - u).abs() <= (m[j].pos - u).abs() {
            j += 1;
        }
        while j > 0 && (m[j - 1].pos - u).abs() < (m[j].pos - u).abs() {
            j -= 1;
        }
        j
    };
    while j < last {
        let gap = m[j + 1].pos - m[j].pos;
        if m[j].voiced && m[j + 1].voiced {
            let ratio = libm::exp2(c.offset(s + gap / 2.0) / 12.0);
            let next = s + gap / ratio;
            // source time to be heard at `next`, relative to how far this grain sits from its own place
            let u = map.src(next);
            let k = nearest(j, u);
            if ratio == 1.0 && k == j + 1 && map.out(m[k].pos) == m[k].pos && s == m[j].pos {
                s = m[k].pos;
                j = k;
            } else if m[k].voiced || k <= j {
                s = next;
                j = if m[k].voiced { k } else { j };
            } else {
                // the voice ends: back to the source's own timing
                s = map.out(m[k].pos).max(s + 0.5 * gap);
                j = k;
            }
        } else {
            // consonants and background: each mark at its mapped place, repeated or skipped as needed
            let want = map.out(m[j + 1].pos);
            if want > s + 1.75 * gap && !m[j].voiced {
                s += gap;
                j = nearest(j, map.src(s)).min(j + 1);
                if j <= last && m[j].voiced {
                    j -= 1;
                }
            } else {
                let mut k = j + 1;
                while k < last && !m[k].voiced && map.out(m[k].pos) < s + 0.5 * (m[k].pos - m[k - 1].pos) {
                    k += 1;
                }
                let t = map.out(m[k].pos);
                s = if t > s { t } else { s + 0.25 * gap };
                j = k;
            }
        }
        if s >= end {
            s = end;
            j = last;
        }
        push(s, j);
    }
    // the voice model takes a whole voiced stretch or none of it, so the voice never changes hands midway
    let mut runs = vec![];
    if world {
        let mut i = 0;
        while i < g.len() {
            let mut k = i;
            while k < g.len() && m[g[k].mark].voiced {
                k += 1;
            }
            if k > i + 1 && i > 0 && k < g.len() && g[i..k].iter().any(|q| !q.exact) {
                g[i..k].iter_mut().for_each(|q| (q.exact, q.world) = (false, true));
                runs.push((i, k - 1));
            }
            i = k + 1;
        }
    }
    // window sides: the source's own spacing between two shifted voice grains, else the output's
    for i in 0..g.len() {
        let side = |a: &Grain, b: &Grain, of: &Grain, right: bool| {
            let d = b.s - a.s;
            if a.exact || b.exact || !m[a.mark].voiced || !m[b.mark].voiced {
                return d;
            }
            let k = of.mark;
            let v = if right && k < last {
                m[k + 1].pos - m[k].pos
            } else if !right && k > 0 {
                m[k].pos - m[k - 1].pos
            } else {
                d
            };
            v / of.step
        };
        g[i].left = if i > 0 { side(&g[i - 1], &g[i], &g[i], false) } else { 1.0 };
        g[i].right = if i + 1 < g.len() { side(&g[i], &g[i + 1], &g[i], true) } else { 1.0 };
    }
    Plan { grains: g, runs }
}

/// A stretch of the output with a level of its own: start, end, dB.
pub type Gain = (i64, i64, f64);

/// The gain at output sample `t`, linear. Each list is in order: the notes, the breaths and sibilants.
pub fn gain_at(lists: [&[Gain]; 2], t: f64, rate: f64) -> f64 {
    let half = 0.005 * rate;
    let mut db = 0.0;
    let near = |l: &'_ [Gain]| {
        let i = l.partition_point(|n| (n.0 as f64) <= t + half);
        i.saturating_sub(3)..i
    };
    for &(start, end, gain) in lists.iter().flat_map(|l| &l[near(l)]) {
        let edge = |d: f64| {
            // d: distance inside the note from one edge
            if d >= half {
                1.0
            } else if d <= -half {
                0.0
            } else {
                0.5 - 0.5 * libm::cos(PI * (d + half) / (2.0 * half))
            }
        };
        db += gain * edge(t - start as f64) * edge(end as f64 - t);
    }
    if db == 0.0 {
        1.0
    } else {
        libm::exp10(db / 20.0)
    }
}

/// Output samples [a, b), before the notes' gain.
fn grains(x: &[f32], prep: &Prepared, plan: &Plan, rd: &Reader, wd: &mut World, rate: f64, a: usize, b: usize) -> Vec<f64> {
    let mut out = vec![0.0f64; b - a];
    let g = &plan.grains;
    // widest window side, to find the first grain that can reach the range
    let first = g.partition_point(|q| q.s < a as f64);
    let mut i0 = first;
    while i0 > 0 && a as f64 - g[i0 - 1].s < 8192.0 {
        i0 -= 1;
    }
    let copied = |i: usize| i + 1 < g.len() && g[i].exact && g[i + 1].exact && g[i + 1].mark == g[i].mark + 1;
    for (i, q) in g.iter().enumerate().skip(i0) {
        if q.s - q.left >= b as f64 && q.s >= b as f64 + 8192.0 {
            break;
        }
        if q.world {
            continue;
        }
        // wholly under the copy below
        if i > 0 && copied(i - 1) && copied(i) {
            continue;
        }
        let lo = libm::ceil(q.s - q.left).max(a as f64);
        let hi = libm::floor(q.s + q.right).min(b as f64 - 1.0);
        if hi < lo {
            continue;
        }
        let p = prep.marks[q.mark].pos;
        let step = if q.flip { -q.step } else { q.step };
        for n in lo as usize..=hi as usize {
            let d = n as f64 - q.s;
            let side = if d < 0.0 { q.left } else { q.right };
            let w = 0.5 + 0.5 * libm::cos(PI * d / side);
            if w > 1e-9 {
                out[n - a] += w * rd.at(x, p + d * step, q.step);
            }
        }
    }
    // between two untouched neighbours the source is copied
    for (i, w) in g.windows(2).enumerate().skip(i0.saturating_sub(1)) {
        if w[0].s >= b as f64 {
            break;
        }
        if copied(i) {
            let lo = (libm::ceil(w[0].s) as usize).max(a);
            let hi = (libm::floor(w[1].s) as usize + 1).min(b).min(x.len());
            for n in lo..hi {
                out[n - a] = x[n] as f64;
            }
        }
    }
    let m = &prep.marks;
    for &(i, k) in plan.runs.iter().skip_while(|r| g[r.1 + 1].s <= a as f64) {
        let (from, first, last, to) = (g[i - 1].s, g[i].s, g[k].s, g[k + 1].s);
        if from >= b as f64 {
            break;
        }
        // the neighbours fade out up to the first pulse and in from the last one
        let lo = (libm::floor(from).max(0.0) as usize).max(a);
        let hi = (libm::ceil(to) as usize).min(b);
        if hi <= lo {
            continue;
        }
        let mut v = vec![0.0; hi - lo];
        for j in i..=k {
            let q = &g[j];
            let near = |u: usize| u < m.len() && m[u].voiced;
            let (l, r) = (if near(q.mark.wrapping_sub(1)) { q.mark - 1 } else { q.mark }, if near(q.mark + 1) { q.mark + 1 } else { q.mark });
            let period = if r > l { (m[r].pos - m[l].pos) / (r - l) as f64 } else { q.right };
            let next = if j < k { g[j + 1].s } else { q.s + period };
            let gap = (crate::dsp::round_up(next) - crate::dsp::round_up(q.s)).max(1.0) as usize;
            wd.add(x, rate, &Pulse { s: q.s, gap, mark: q.mark, pos: m[q.mark].pos, period, step: q.step }, &mut v, lo);
        }
        for (n, v) in v.iter().enumerate() {
            let t = (lo + n) as f64;
            let w = if t < first {
                0.5 + 0.5 * libm::cos(PI * (first - t) / (first - from))
            } else if t > last {
                0.5 + 0.5 * libm::cos(PI * ((t - last) / (to - last)).min(1.0))
            } else {
                1.0
            };
            out[lo + n - a] += w * v;
        }
    }
    out
}

/// Output samples [a, b).
pub fn render(
    x: &[f32],
    p: &Project,
    prep: &Prepared,
    plan: &Plan,
    lists: [&[Gain]; 2],
    rd: &Reader,
    wd: &mut World,
    a: usize,
    b: usize,
) -> Vec<f32> {
    let b = b.min(x.len());
    if a >= b {
        return vec![];
    }
    let g = &plan.grains;
    let m = &prep.marks;
    let rate = p.audio.rate as f64;
    // level: a re-spaced voice keeps the level of its source, measured around each grain
    const SMOOTH: usize = 3;
    let i0 = g.partition_point(|q| q.s < a as f64).saturating_sub(1);
    let i1 = (g.partition_point(|q| q.s < b as f64) + 1).min(g.len());
    let free = |i: usize| m[g[i].mark].voiced && !g[i].exact;
    let any = (i0..i1).any(free);
    let mut gain: Vec<f64> = vec![1.0; i1 - i0];
    let mut wide = (a, b);
    let mut y;
    if any {
        let (j0, j1) = (i0.saturating_sub(SMOOTH), (i1 + SMOOTH).min(g.len()));
        let span = |q: &Grain| 2.0 * q.left.max(q.right).min(0.02 * rate).max(0.0025 * rate);
        let lo = (j0..j1).map(|i| g[i].s - span(&g[i])).fold(a as f64, f64::min).max(0.0) as usize;
        let hi = (j0..j1).map(|i| g[i].s + span(&g[i]) + 1.0).fold(b as f64, f64::max).min(x.len() as f64) as usize;
        wide = (lo, hi);
        y = grains(x, prep, plan, rd, wd, rate, lo, hi);
        // power through a Hann window, so a window that is not a whole number of periods still reads right
        let power = |read: &dyn Fn(usize) -> f64, c: f64, w: f64, len: usize| {
            let (l, h) = (libm::ceil(c - w).max(0.0) as usize, (libm::floor(c + w) as usize + 1).min(len));
            let (mut s, mut t) = (0.0, 0.0);
            for n in l..h {
                let k = 0.5 + 0.5 * libm::cos(PI * (n as f64 - c) / w);
                let v = read(n);
                s += k * v * v;
                t += k;
            }
            s / t.max(1e-9)
        };
        let raw: Vec<f64> = (j0..j1)
            .map(|i| {
                if !free(i) {
                    return 0.0;
                }
                let q = &g[i];
                let w = span(q);
                let e = power(&|n| x[n] as f64, m[q.mark].pos, w, x.len());
                let o = power(&|n| y[n - lo], q.s, w, hi);
                if e < 1e-12 || o < 1e-12 {
                    0.0
                } else {
                    (0.5 * libm::log(e / o)).clamp(-0.7, 0.7)
                }
            })
            .collect();
        for i in i0..i1 {
            if free(i) {
                let r = i.saturating_sub(SMOOTH).max(j0)..(i + SMOOTH + 1).min(j1);
                let k = r.len() as f64;
                gain[i - i0] = libm::exp(r.map(|u| raw[u - j0]).sum::<f64>() / k);
            }
        }
    } else {
        y = grains(x, prep, plan, rd, wd, rate, a, b);
    }
    let gains = lists.iter().any(|l| !l.is_empty());
    let mut i = 0;
    (a..b)
        .map(|n| {
            let t = n as f64;
            let mut v = std::mem::take(&mut y[n - wide.0]);
            if any {
                while i + 1 < i1 - i0 && g[i0 + i + 1].s <= t {
                    i += 1;
                }
                let k = (i + 1).min(i1 - i0 - 1);
                let (q, r) = (&g[i0 + i], &g[i0 + k]);
                if gain[i] != 1.0 || gain[k] != 1.0 {
                    let f = if r.s > q.s { ((t - q.s) / (r.s - q.s)).clamp(0.0, 1.0) } else { 0.0 };
                    v *= gain[i] + f * (gain[k] - gain[i]);
                }
            }
            if gains {
                v *= gain_at(lists, t, rate);
            }
            v as f32
        })
        .collect()
}
