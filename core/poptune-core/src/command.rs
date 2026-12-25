//! Every edit of a project (docs/spec.md 3, 5.2, 6). The editor only sends these.

use crate::dsp::{median, round_up};
use crate::model::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Command {
    /// whole semitones; the note lands in the lane unless `keep`
    Transpose { ids: Vec<String>, by: i32, #[serde(default)] keep: bool },
    /// deviation from the lane, cents: `by` relative, or `to` absolute; stops at +-50
    Fine { ids: Vec<String>, #[serde(default)] by: f64, #[serde(default)] to: Option<f64> },
    Perfect { ids: Vec<String> },
    Original { ids: Vec<String> },
    ResetCurve { ids: Vec<String> },
    /// every note back to the analysis, positions included
    ResetAll,
    /// driftIn, driftOut, vibrato, gain, formant: `by` relative, or `to` absolute
    Param { ids: Vec<String>, name: String, #[serde(default)] by: f64, #[serde(default)] to: Option<f64> },
    /// Pitch Correction slider, 0..100
    Correct { ids: Vec<String>, amount: i32 },
    /// Scale Quantize Q
    ScaleQuantize { ids: Vec<String> },
    /// `around`: the sound on each side stretches or shortens as far as it takes (retime.rs); otherwise only the
    /// touching notes give way
    Move { ids: Vec<String>, by: i64, #[serde(default)] around: bool },
    /// back to the time and the length sung
    OriginalTime { ids: Vec<String> },
    /// edge: "start" | "end"
    Resize { id: String, edge: String, by: i64, #[serde(default)] around: bool },
    /// Time Quantize Q
    TimeQuantize { ids: Vec<String>, #[serde(default)] around: bool },
    /// `at`: output sample
    Split { id: String, at: i64 },
    Join { ids: Vec<String> },
    /// the notes go away; their sound is no longer corrected
    Delete { ids: Vec<String> },
    /// Pencil: a note where none was found, between output samples `from` and `to` (the same for a click)
    Draw { from: i64, to: i64 },
    /// the level of the breaths or of the sibilants (`kind`), or of the one at source sample `at`:
    /// `by` relative, or `to` absolute, dB
    Noise {
        #[serde(default)]
        kind: Option<String>,
        #[serde(default)]
        at: Option<i64>,
        #[serde(default)]
        by: f64,
        #[serde(default)]
        to: Option<f64>,
    },
    /// looks for the breaths and sibilants of a project made before PopTune knew them (`Session` does it)
    FindNoises,
    /// replaces the track settings
    Track { track: Track },
    /// notes matched to a written score: [sample, MIDI] onsets
    Propose { score: Vec<(f64, f64)> },
    /// several edits as one step
    Many { list: Vec<Command> },
}

pub const SCALES: &[(&str, &[u8])] = &[
    ("major", &[0, 2, 4, 5, 7, 9, 11]),
    ("minor", &[0, 2, 3, 5, 7, 8, 10]),
    ("harmonicMinor", &[0, 2, 3, 5, 7, 8, 11]),
    ("melodicMinor", &[0, 2, 3, 5, 7, 9, 11]),
    ("dorian", &[0, 2, 3, 5, 7, 9, 10]),
    ("phrygian", &[0, 1, 3, 5, 7, 8, 10]),
    ("lydian", &[0, 2, 4, 6, 7, 9, 11]),
    ("mixolydian", &[0, 2, 4, 5, 7, 9, 10]),
    ("locrian", &[0, 1, 3, 5, 6, 8, 10]),
    ("majorPentatonic", &[0, 2, 4, 7, 9]),
    ("minorPentatonic", &[0, 3, 5, 7, 10]),
    ("blues", &[0, 3, 5, 6, 7, 10]),
    ("chromatic", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
];

/// Nearest pitch of the scale; a tie goes down.
fn nearest(track: &Track, m: f64) -> f64 {
    let Some(root) = track.scale_root else {
        return -round_up(-m); // ties down
    };
    let set = SCALES.iter().find(|s| s.0 == track.scale).map_or(SCALES[0].1, |s| s.1);
    let c = libm::floor(m) as i32;
    let mut best = f64::INFINITY;
    for p in c - 12..=c + 12 {
        let deg = (p - root as i32).rem_euclid(12) as u8;
        if set.contains(&deg) && (p as f64 - m).abs() < (best - m).abs() - 1e-9 {
            best = p as f64;
        }
    }
    best
}

/// Length of a grid step in samples: "bar", "beat", "1/16", "1/8T", "tick"; None for "off".
pub fn grid(track: &Track, rate: f64, id: &str) -> Option<f64> {
    let quarter = 60.0 / track.bpm * rate;
    let beat = quarter * 4.0 / track.meter[1] as f64;
    match id {
        "off" => None,
        "bar" => Some(beat * track.meter[0] as f64),
        "beat" => Some(beat),
        "division" => Some(quarter / 4.0),
        "tick" => Some(quarter / 960.0),
        _ => {
            let (num, trip) = match id.strip_suffix('T') {
                Some(s) => (s, 2.0 / 3.0),
                None => (id, 1.0),
            };
            let d: f64 = num.strip_prefix("1/")?.parse().ok()?;
            (d >= 1.0).then(|| quarter * 4.0 / d * trip)
        }
    }
}
/// Nearest grid line, samples.
pub fn snap(track: &Track, rate: f64, id: &str, t: f64) -> f64 {
    match grid(track, rate, id) {
        Some(g) => track.first_beat as f64 + round_up((t - track.first_beat as f64) / g) * g,
        None => t,
    }
}

fn touches(a: &Note, b: &Note, hop: i64) -> bool {
    b.start - a.end() <= hop
}

fn min_len(p: &Project) -> i64 {
    (MIN_NOTE * p.audio.rate as f64) as i64
}

/// Tries the delta `by` on a copy and keeps the largest part of it that leaves a valid project.
fn slide(p: &mut Project, by: i64, edit: &dyn Fn(&mut Vec<Note>, i64)) {
    let min = min_len(p);
    let frames = p.audio.frames as i64;
    let valid = |v: &[Note]| {
        v.iter().enumerate().all(|(i, n)| {
            let r = n.len as f64 / n.srcl() as f64;
            let same = n.len == n.srcl();
            n.start >= 0
                && n.end() <= frames
                && (same || (n.len >= min && (0.25..=4.0).contains(&r)))
                && (i == 0 || v[i - 1].end() <= n.start)
        })
    };
    let run = |d: i64| {
        let mut v = p.notes.clone();
        edit(&mut v, d);
        valid(&v).then_some(v)
    };
    if let Some(v) = farthest(by, run) {
        p.notes = v;
    }
}
/// `run(by)`, or `run` of the largest part of `by` that it accepts.
pub(crate) fn farthest<T>(by: i64, run: impl Fn(i64) -> Option<T>) -> Option<T> {
    run(by).or_else(|| {
        let (mut ok, mut bad) = (0i64, by);
        while (bad - ok).abs() > 1 {
            let mid = ok + (bad - ok) / 2;
            if run(mid).is_some() {
                ok = mid;
            } else {
                bad = mid;
            }
        }
        run(ok)
    })
}

/// Moves the start of note `i` by `d`, its end staying; a touching neighbour follows.
fn move_start(v: &mut [Note], touch: bool, i: usize, d: i64) {
    v[i].start += d;
    v[i].len -= d;
    if touch && i > 0 {
        v[i - 1].len += d;
    }
}
fn move_end(v: &mut [Note], touch: bool, i: usize, d: i64) {
    v[i].len += d;
    if touch && i + 1 < v.len() {
        v[i + 1].start += d;
        v[i + 1].len -= d;
    }
}

fn level(now: f64, by: f64, to: Option<f64>) -> f64 {
    round_up(to.unwrap_or(now + by)).clamp(-30.0, 30.0)
}
fn param(n: &mut Note, name: &str, by: f64, to: Option<f64>) -> Result<(), String> {
    let int = |v: i32, lo: f64, hi: f64| round_up(to.unwrap_or(v as f64 + by)).clamp(lo, hi) as i32;
    match name {
        "driftIn" => n.drift_in = int(n.drift_in, -300.0, 300.0),
        "driftOut" => n.drift_out = int(n.drift_out, -300.0, 300.0),
        "vibrato" => n.vibrato = int(n.vibrato, 0.0, 200.0),
        "formant" => n.formant = int(n.formant, -100.0, 100.0),
        "gain" => n.gain = level(n.gain, by, to),
        _ => return Err(format!("unknown parameter {name}")),
    }
    Ok(())
}

/// Applies a command. `a` gives the detected curve; `original` the notes of the analysis.
pub fn apply(p: &mut Project, a: &Analysis, cmd: &Command) -> Result<(), String> {
    let hop = a.hop as i64;
    let rate = a.rate as f64;
    let ids = |ids: &Vec<String>, p: &Project| -> Vec<usize> {
        p.notes.iter().enumerate().filter(|(_, n)| ids.contains(&n.id)).map(|(i, _)| i).collect()
    };
    match cmd {
        Command::Transpose { ids: s, by, keep } => {
            for i in ids(s, p) {
                let n = &mut p.notes[i];
                let lane = n.lane() + by;
                let first = round_up(n.pitch) as i32;
                let lane = lane.clamp(first - 24, first + 24);
                let o = lane as f64 + if *keep { n.dev() / 100.0 } else { 0.0 } - n.pitch;
                if *by != 0 {
                    n.set_offset(o);
                }
            }
        }
        Command::Fine { ids: s, by, to } => {
            for i in ids(s, p) {
                let n = &mut p.notes[i];
                let lane = n.lane() as f64;
                let d = to.unwrap_or(n.dev() + by).clamp(-50.0, 50.0);
                // +50 would round to the next lane: stay just under it
                n.set_offset(lane + d.min(49.99) / 100.0 - n.pitch);
            }
        }
        Command::Perfect { ids: s } => {
            for i in ids(s, p) {
                let n = &mut p.notes[i];
                n.set_offset(n.lane() as f64 - n.pitch);
            }
        }
        Command::Original { ids: s } => ids(s, p).into_iter().for_each(|i| p.notes[i].reset_pitch()),
        Command::ResetCurve { ids: s } => ids(s, p).into_iter().for_each(|i| p.notes[i].reset_curve()),
        Command::ResetAll => {
            let fresh = Project::from_analysis(a, p.audio.frames);
            p.notes = fresh.notes;
            for n in &mut p.notes {
                n.id = String::new();
            }
            for i in 0..p.notes.len() {
                p.notes[i].id = p.new_id();
            }
            for z in p.noises.iter_mut().flatten() {
                z.gain = 0.0;
            }
        }
        Command::Param { ids: s, name, by, to } => {
            for i in ids(s, p) {
                param(&mut p.notes[i], name, *by, *to)?;
            }
        }
        Command::Correct { ids: s, amount } => {
            let k = (*amount).clamp(0, 100);
            for i in ids(s, p) {
                let base = p.notes[i].pitch + p.notes[i].semi as f64;
                let q = nearest(&p.track, base);
                let f = k as f64 / 100.0;
                let n = &mut p.notes[i];
                n.set_offset((1.0 - f) * base + f * q - n.pitch);
                n.corr = k;
            }
        }
        Command::ScaleQuantize { ids: s } => {
            if p.track.scale_root.is_some() {
                for i in ids(s, p) {
                    let lane = p.notes[i].lane() as f64;
                    let q = nearest(&p.track, lane);
                    let n = &mut p.notes[i];
                    n.set_offset(n.offset() + q - lane);
                }
            }
        }
        Command::Move { ids: s, by, around: true } => {
            let sel = ids(s, p);
            crate::retime::shift(p, &sel, *by, None);
        }
        Command::OriginalTime { ids: s } => {
            let sel = ids(s, p);
            if sel.len() == p.notes.len() {
                for n in &mut p.notes {
                    (n.start, n.len) = (n.src0(), n.srcl());
                }
            } else {
                // twice: the first notes may have waited for the room the last ones held
                for i in sel.iter().chain(&sel) {
                    crate::retime::back(p, *i);
                }
            }
        }
        Command::Move { ids: s, by, .. } => {
            let sel = ids(s, p);
            let tl: Vec<bool> =
                (0..p.notes.len()).map(|i| i > 0 && touches(&p.notes[i - 1], &p.notes[i], hop)).collect();
            slide(p, *by, &|v, d| {
                for &i in &sel {
                    v[i].start += d;
                }
                for &i in &sel {
                    if tl[i] && !sel.contains(&(i - 1)) {
                        v[i - 1].len += d;
                    }
                    if i + 1 < v.len() && tl[i + 1] && !sel.contains(&(i + 1)) {
                        v[i + 1].start += d;
                        v[i + 1].len -= d;
                    }
                }
            });
        }
        Command::Resize { id, edge, by, around } => {
            let i = p.notes.iter().position(|n| &n.id == id).ok_or("no such note")?;
            if *around {
                crate::retime::edge(p, i, edge == "start", *by);
                return Ok(());
            }
            if edge == "start" {
                let t = i > 0 && touches(&p.notes[i - 1], &p.notes[i], hop);
                slide(p, *by, &|v, d| move_start(v, t, i, d));
            } else {
                let t = i + 1 < p.notes.len() && touches(&p.notes[i], &p.notes[i + 1], hop);
                slide(p, *by, &|v, d| move_end(v, t, i, d));
            }
        }
        Command::TimeQuantize { ids: s, around } => {
            let id = p.track.time_quantize.clone();
            if grid(&p.track, rate, &id).is_some() {
                let mut last = None;
                for i in ids(s, p) {
                    // from the original start, so that Strength can be moved back and forth
                    let from = p.notes[i].src0() as f64;
                    let to = from + (snap(&p.track, rate, &id, from) - from) * p.track.strength as f64 / 100.0;
                    let by = round_up(to) as i64 - p.notes[i].start;
                    if *around {
                        // the notes already on the grid stay on it
                        crate::retime::shift(p, &[i], by, last);
                        last = Some(i);
                        continue;
                    }
                    let one = Command::Move { ids: vec![p.notes[i].id.clone()], by, around: false };
                    apply(p, a, &one)?;
                }
            }
        }
        Command::Split { id, at } => {
            let i = p.notes.iter().position(|n| &n.id == id).ok_or("no such note")?;
            let n = p.notes[i].clone();
            let min = min_len(p);
            let cut = n.src0() + round_up((at - n.start) as f64 * n.srcl() as f64 / n.len as f64) as i64;
            if at - n.start < min || n.end() - at < min || cut - n.src0() < min || n.src1() - cut < min {
                return Err("too close to the edge of the note".into());
            }
            let (mut l, mut r) = (n.clone(), n.clone());
            l.id = p.new_id();
            r.id = p.new_id();
            l.len = at - n.start;
            l.src_start = Some(n.src0());
            l.src_len = Some(cut - n.src0());
            l.slur = true;
            r.start = *at;
            r.len = n.end() - at;
            r.src_start = Some(cut);
            r.src_len = Some(n.src1() - cut);
            // the half ramps are not the whole's: only an untouched curve splits without a trace
            l.drift_out = 0;
            r.drift_in = 0;
            for h in [&mut l, &mut r] {
                measure(h, a);
                let o = n.offset();
                h.set_offset(o);
            }
            p.notes.splice(i..=i, [l, r]);
        }
        Command::Join { ids: s } => {
            let sel = ids(s, p);
            if sel.len() < 2 || sel.windows(2).any(|w| w[1] != w[0] + 1) {
                return Err("select notes that follow each other".into());
            }
            let v: Vec<Note> = sel.iter().map(|&i| p.notes[i].clone()).collect();
            let (first, last) = (&v[0], &v[v.len() - 1]);
            let mean = |f: &dyn Fn(&Note) -> f64| {
                v.iter().map(|n| f(n) * n.len as f64).sum::<f64>() / v.iter().map(|n| n.len as f64).sum::<f64>()
            };
            let mut n = first.clone();
            n.id = p.new_id();
            n.len = last.end() - first.start;
            n.src_start = Some(first.src0());
            n.src_len = Some(last.src1() - first.src0());
            n.slur = last.slur;
            n.drift_out = last.drift_out;
            n.vibrato = round_up(mean(&|x| x.vibrato as f64)) as i32;
            n.formant = round_up(mean(&|x| x.formant as f64)) as i32;
            n.gain = round_up(mean(&|x| x.gain));
            n.target = None;
            let o = mean(&|x| x.offset());
            measure(&mut n, a);
            n.set_offset(o);
            p.notes.splice(sel[0]..=sel[sel.len() - 1], [n]);
        }
        Command::Delete { ids: s } => p.notes.retain(|n| !s.contains(&n.id)),
        Command::Draw { from, to } => draw(p, a, *from, *to)?,
        Command::Noise { kind, at, by, to } => {
            for z in p.noises.iter_mut().flatten() {
                if at.map_or(kind.is_some(), |t| t == z.start) && kind.as_ref().is_none_or(|k| *k == z.kind) {
                    z.gain = level(z.gain, *by, *to);
                }
            }
        }
        Command::FindNoises => return Err("the sound is needed".into()),
        Command::Track { track } => p.track = track.clone(),
        Command::Many { list } => {
            for c in list {
                apply(p, a, c)?;
            }
        }
        Command::Propose { score } => crate::propose::score_v1(&mut p.notes, score, rate),
    }
    p.check()
}

/// A new note on the voiced frames of the gap that holds `from`.
fn draw(p: &mut Project, a: &Analysis, from: i64, to: i64) -> Result<(), String> {
    let hop = a.hop as i64;
    let i = p.notes.partition_point(|n| n.start <= from);
    if i > 0 && p.notes[i - 1].end() > from {
        return Err("there is a note here already".into());
    }
    let frames = p.audio.frames as i64;
    // the gap: output and source
    let (g0, u0) = i.checked_sub(1).map_or((0, 0), |k| (p.notes[k].end(), p.notes[k].src1()));
    let (g1, u1) = p.notes.get(i).map_or((frames, frames), |n| (n.start, n.src0()));
    let same = g1 - g0 == u1 - u0;
    let scale = |t: i64, (a, b): (i64, i64), (u, v): (i64, i64)| match b - a {
        _ if same => t - a + u,
        0 => u,
        d => u + round_up((t - a) as f64 * (v - u) as f64 / d as f64) as i64,
    };
    let src = |t: i64| scale(t.clamp(g0, g1), (g0, g1), (u0, u1));
    let sung = |k: i64| k * hop >= u0 && k * hop <= u1 && a.frames.get(k as usize).is_some_and(|f| f.voiced);
    let nothing = || "no pitch found here".to_string();
    let (x, y) = (src(from.min(to)), src(from.max(to)));
    let (s, e) = if from == to {
        // a click takes the whole sung stretch
        let c = x / hop;
        let k = (0..=5).flat_map(|d| [c - d, c + d]).find(|&k| sung(k)).ok_or_else(nothing)?;
        let (mut b, mut e) = (k, k);
        while sung(b - 1) {
            b -= 1;
        }
        while sung(e + 1) {
            e += 1;
        }
        (b * hop, (e + 1) * hop)
    } else {
        let mut v = (x / hop..=y / hop).filter(|&k| sung(k));
        let b = v.next().ok_or_else(nothing)?;
        let e = v.last().ok_or_else(nothing)?;
        ((b * hop).max(x), ((e + 1) * hop).min(y))
    };
    let (s, e) = (s.max(u0), e.min(u1));
    let (start, end) = (scale(s, (u0, u1), (g0, g1)), scale(e, (u0, u1), (g0, g1)));
    if (e - s).min(end - start) < min_len(p) {
        return Err(nothing());
    }
    let mut n = Note {
        id: p.new_id(),
        start,
        len: end - start,
        src_start: Some(s),
        src_len: Some(e - s),
        pitch: 0.0,
        energy: 0.0,
        score: 0.0,
        slur: false,
        fine: 0.0,
        semi: 0,
        target: None,
        drift_in: 0,
        drift_out: 0,
        vibrato: 100,
        gain: 0.0,
        formant: 0,
        corr: 0,
    };
    measure(&mut n, a);
    if n.score == 0.0 {
        return Err(nothing());
    }
    p.notes.insert(i, n);
    Ok(())
}

/// Pitch, energy and score of a note from its own frames.
fn measure(n: &mut Note, a: &Analysis) {
    let hop = a.hop as i64;
    let k0 = ((n.src0() + hop - 1) / hop) as usize;
    let k1 = ((n.src1() / hop) as usize).min(a.frames.len() - 1);
    let f = &a.frames[k0.min(k1)..=k1];
    let mut ps: Vec<f64> = f.iter().filter(|f| f.voiced).map(|f| f.midi).collect();
    n.score = crate::detect::r4(ps.len() as f64 / f.len() as f64);
    n.energy = crate::detect::r4(f.iter().map(|f| f.level).sum::<f64>() / f.len() as f64);
    if !ps.is_empty() {
        n.pitch = median(&mut ps);
    }
}
