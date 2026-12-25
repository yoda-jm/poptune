//! Output time -> source time (docs/spec.md 5.1): straight lines between the notes' edges; inside each
//! line, consonants keep their length and the voice (or the background) takes the change.

use crate::model::Project;
use crate::psola::{Class, Prepared};

#[derive(Clone, Debug)]
pub struct TimeMap {
    /// (output, source), both increasing
    pub pts: Vec<(f64, f64)>,
    pub identity: bool,
}

impl TimeMap {
    pub fn new(p: &Project, prep: &Prepared, hop: usize) -> TimeMap {
        let n = p.audio.frames as f64;
        let identity = p.notes.iter().all(|x| x.start == x.src0() && x.len == x.srcl());
        if identity {
            return TimeMap { pts: vec![(0.0, 0.0), (n, n)], identity };
        }
        let mut anchors = vec![(0.0, 0.0)];
        for x in &p.notes {
            anchors.push((x.start as f64, x.src0() as f64));
            anchors.push((x.end() as f64, x.src1() as f64));
        }
        anchors.push((n, n));
        anchors.dedup();
        let mut pts = vec![anchors[0]];
        for w in anchors.windows(2) {
            let sung = p.notes.iter().any(|x| x.src0() as f64 == w[0].1 && x.src1() as f64 == w[1].1);
            segment(&mut pts, w[0], w[1], sung, prep, hop);
        }
        TimeMap { pts, identity }
    }
    fn find(&self, t: f64, key: impl Fn(&(f64, f64)) -> f64) -> usize {
        self.pts.partition_point(|p| key(p) <= t).clamp(1, self.pts.len() - 1)
    }
    /// Source time heard at output time `t`.
    pub fn src(&self, t: f64) -> f64 {
        if self.identity {
            return t;
        }
        let i = self.find(t, |p| p.0);
        let ((a, u), (b, v)) = (self.pts[i - 1], self.pts[i]);
        if b - a == v - u {
            t + (u - a)
        } else if b > a {
            u + (t - a) * (v - u) / (b - a)
        } else {
            v
        }
    }
    /// Output time at which source time `u` is heard.
    pub fn out(&self, u: f64) -> f64 {
        if self.identity {
            return u;
        }
        let i = self.find(u, |p| p.1);
        let ((a, s), (b, v)) = (self.pts[i - 1], self.pts[i]);
        if b - a == v - s {
            u + (a - s)
        } else if v > s {
            a + (u - s) * (b - a) / (v - s)
        } else {
            b
        }
    }
}

fn segment(
    pts: &mut Vec<(f64, f64)>,
    (a, u): (f64, f64),
    (b, v): (f64, f64),
    sung: bool,
    prep: &Prepared,
    hop: usize,
) {
    let (out, src) = (b - a, v - u);
    if out == src || src <= 0.0 {
        pts.push((b, v));
        return;
    }
    // pieces of the source by class, cut half-way between frames
    let h = hop as f64;
    let class = |s: f64| prep.class[(crate::dsp::round_up(s / h).max(0.0) as usize).min(prep.class.len() - 1)];
    let mut pieces: Vec<(f64, Class)> = vec![];
    let mut s = u;
    while s < v {
        let next = ((libm::floor(s / h - 0.5) + 1.5) * h).min(v);
        let next = if next <= s { (s + h).min(v) } else { next };
        let c = class((s + next) / 2.0);
        match pieces.last_mut() {
            Some(l) if l.1 == c => l.0 += next - s,
            _ => pieces.push((next - s, c)),
        }
        s = next;
    }
    let total = |f: &dyn Fn(Class) -> bool| pieces.iter().filter(|p| f(p.1)).map(|p| p.0).sum::<f64>();
    // who gives way: in a note the voice, elsewhere the background; then both; then everything
    let first = if sung { Class::Voiced } else { Class::Quiet };
    let (lo, hi) = if sung { (0.25, 4.0) } else { (0.2, 1e9) };
    let main = total(&|c| c == first);
    let soft = total(&|c| c != Class::Unvoiced);
    let ok = |len: f64, lo: f64, hi: f64| len > 0.0 && (lo..=hi).contains(&((out - (src - len)) / len));
    let (len, who): (f64, &dyn Fn(Class) -> bool) = if ok(main, lo, hi) {
        (main, &|c| c == first)
    } else if ok(soft, 0.25, 4.0) {
        (soft, &|c| c != Class::Unvoiced)
    } else {
        (src, &|_| true)
    };
    let r = (out - (src - len)) / len;
    let (mut t, mut s) = (a, u);
    for (l, c) in &pieces {
        s += l;
        t += if who(*c) { l * r } else { *l };
        pts.push((t, s));
    }
    *pts.last_mut().unwrap() = (b, v);
}
