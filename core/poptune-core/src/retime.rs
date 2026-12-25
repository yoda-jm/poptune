//! Notes moved in time with what surrounds them (docs/spec.md 5.1b). The moved notes keep their length; on each
//! side the nearest held note or silence takes the change, then the next one once it has given all it can.
//! What lies in between (a very short note, a consonant) goes along with the moved notes.

use crate::model::{Note, Project};

/// a note shorter than this goes along: too short to be stretched well; no note is shortened below it, seconds
const SHORT: f64 = 0.12;
/// a hole shorter than this is a consonant, and goes along, seconds
const HOLE: f64 = 0.15;
/// how far a held note gives way, as a share of its sung length
const NOTE: (f64, f64) = (0.5, 2.0);
const SILENCE: (f64, f64) = (0.3, 3.0);

/// A note or a hole: its length now, as sung, and how far it may go.
struct Span {
    len: i64,
    sung: i64,
    lo: i64,
    hi: i64,
}

/// Hole, note, hole, note, ..., hole.
fn spans(p: &Project) -> Vec<Span> {
    let rate = p.audio.rate as f64;
    let end = p.audio.frames as i64;
    let mut v = vec![];
    let (mut t, mut u) = (0, 0);
    let mut push = |len: i64, sung: i64, least: f64, (lo, hi): (f64, f64)| {
        let fixed = (sung as f64) < least * rate;
        let at = |k: f64| if fixed { len } else { (k * sung as f64) as i64 };
        let least = if hi > NOTE.1 { 0 } else { (least * rate) as i64 };
        v.push(Span { len, sung, lo: at(lo).max(least).min(len), hi: at(hi).max(len) });
    };
    for n in &p.notes {
        push(n.start - t, n.src0() - u, HOLE, SILENCE);
        push(n.len, n.srcl(), SHORT, NOTE);
        (t, u) = (n.end(), n.src1());
    }
    push(end - t, end - u, HOLE, SILENCE);
    v
}

/// Gives `by` samples to the spans `at`, nearest first. False if they cannot take it all.
fn give(v: &mut [Span], at: &[usize], mut by: i64) -> bool {
    let grow = by > 0;
    let mut take = |s: &mut Span, to: i64| {
        let room = to - s.len;
        let d = if grow { room.clamp(0, by) } else { room.clamp(by, 0) };
        s.len += d;
        by -= d;
    };
    let free: Vec<usize> = at.iter().copied().filter(|&i| v[i].lo < v[i].hi).collect();
    // what an earlier move took is given back first, the last taken first: there and back leaves no trace
    let taken = |s: &Span| if grow { s.len < s.sung } else { s.len > s.sung };
    let run = free.iter().take_while(|&&i| taken(&v[i])).count();
    for &i in free[..run].iter().rev() {
        let to = v[i].sung;
        take(&mut v[i], to);
    }
    for &i in &free {
        let to = if grow { v[i].hi } else { v[i].lo };
        take(&mut v[i], to);
    }
    by == 0
}

/// The notes once those of `sel` (their places, in order) have moved by `by` samples; None if there is no room.
/// The start of note `keep` and what is before it do not move.
fn moved(p: &Project, sel: &[usize], by: i64, keep: Option<usize>) -> Option<Vec<Note>> {
    let mut v = spans(p);
    // groups of notes that follow each other, as places in `v`; the spans free to give on each side
    let mut groups: Vec<(usize, usize)> = vec![];
    for &i in sel {
        match groups.last_mut() {
            Some(g) if g.1 + 2 == 2 * i + 1 => g.1 += 2,
            _ => groups.push((2 * i + 1, 2 * i + 1)),
        }
    }
    let sides: Vec<(Vec<usize>, Vec<usize>)> = (0..groups.len())
        .map(|k| {
            let from = if k == 0 { keep.map_or(0, |i| 2 * i + 1) } else { groups[k - 1].1 + 1 };
            let to = groups.get(k + 1).map_or(v.len(), |g| g.0);
            ((from..groups[k].0).rev().collect(), (groups[k].1 + 1..to).collect())
        })
        .collect();
    // the growing sides first: a note between two groups grows on one side and shrinks on the other
    for grow in [true, false] {
        for (before, after) in &sides {
            let (at, d) = if (by > 0) == grow { (before, by) } else { (after, -by) };
            if !give(&mut v, at, d) {
                return None;
            }
        }
    }
    let mut out = p.notes.clone();
    lay(&mut out, &v);
    Some(out)
}

fn lay(notes: &mut [Note], v: &[Span]) {
    let mut t = 0;
    for (n, s) in notes.iter_mut().zip(v.chunks(2)) {
        n.start = t + s[0].len;
        n.len = s[1].len;
        t = n.end();
    }
}

/// Note `i` back to the time and the length it was sung with, as far as there is room.
pub fn back(p: &mut Project, i: usize) {
    let mut v = spans(p);
    let n = &p.notes[i];
    let d = n.srcl() - n.len;
    if d != 0 {
        let after: Vec<usize> = (2 * i + 2..v.len()).collect();
        if !give(&mut v, &after, -d) {
            return;
        }
        v[2 * i + 1].len += d;
        lay(&mut p.notes, &v);
    }
    let by = p.notes[i].src0() - p.notes[i].start;
    shift(p, &[i], by, None);
}

/// Moves one edge of note `i`; its own sound takes the change on one side, what surrounds it on the other.
pub fn edge(p: &mut Project, i: usize, start: bool, by: i64) {
    let least = (crate::model::MIN_NOTE * p.audio.rate as f64) as i64;
    let run = |d: i64| {
        let mut v = spans(p);
        let at: Vec<usize> = if start { (0..2 * i + 1).rev().collect() } else { (2 * i + 2..v.len()).collect() };
        let grow = if start { -d } else { d };
        let n = &mut v[2 * i + 1];
        n.len += grow;
        if n.len != n.sung && (n.len < least || !(0.25..=4.0).contains(&(n.len as f64 / n.sung as f64))) {
            return None;
        }
        give(&mut v, &at, -grow).then(|| {
            let mut out = p.notes.clone();
            lay(&mut out, &v);
            out
        })
    };
    if let Some(v) = crate::command::farthest(by, run) {
        p.notes = v;
    }
}

/// Moves by `by`, or as far as there is room.
pub fn shift(p: &mut Project, sel: &[usize], by: i64, keep: Option<usize>) {
    if by == 0 || sel.is_empty() {
        return;
    }
    if let Some(v) = crate::command::farthest(by, |d| moved(p, sel, d, keep)) {
        p.notes = v;
    }
}
