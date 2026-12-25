//! T-M1 .. T-M3, T-X1, T-X2 (docs/spec.md 9.1)
mod common;
use common::*;
use poptune_core::command::{apply, Command, SCALES};
use poptune_core::{Analysis, Frame, Note, Project, Session, Track};

fn note(pitch: f64, start: i64, len: i64) -> Note {
    serde_json::from_value(serde_json::json!({
        "start": start, "len": len, "pitch": pitch, "energy": -20.0, "score": 1.0, "slur": false }))
    .unwrap()
}
/// Notes on a flat curve, no sound.
fn made(notes: &[(f64, i64, i64)], samples: usize) -> (Analysis, Project) {
    let hop = 441;
    let ns: Vec<Note> = notes.iter().map(|&(p, s, l)| note(p, s, l)).collect();
    let frames = (0..samples / hop + 1)
        .map(|k| {
            let t = (k * hop) as i64;
            let n = ns.iter().find(|n| n.start <= t && t < n.end());
            Frame { level: if n.is_some() { -20.0 } else { -90.0 }, midi: n.map_or(69.0, |n| n.pitch), voiced: n.is_some() }
        })
        .collect();
    let a = Analysis { rate: 44100, hop, frames, notes: ns };
    let p = Project::from_analysis(&a, samples);
    (a, p)
}
fn cmd(s: &str) -> Command {
    serde_json::from_str(s).unwrap()
}
fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} is not {b}");
}

#[test]
fn t_m1_random_commands() {
    let notes: Vec<_> = (0..14).map(|i| (52.0 + 1.37 * i as f64, 5000 + i * 21000, if i % 3 == 0 { 21000 } else { 15000 })).collect();
    let (a, p0) = made(&notes, 320_000);
    let mut r = Rng(20251225);
    let (mut done, mut refused) = (0, 0);
    let mut seen = std::collections::BTreeMap::new();
    for _ in 0..50 {
        let mut s = Session::open(vec![0.0; 320_000], a.clone(), p0.clone(), Default::default());
        let mut count = 0;
        for _ in 0..200 {
            let n = s.project.notes.len();
            let k = r.below(n.max(1));
            let m = (k + 1 + r.below(3)).min(n);
            let ids: Vec<String> = s.project.notes[k.min(m)..m].iter().map(|n| n.id.clone()).collect();
            let id = ids.first().cloned().unwrap_or_default();
            let by = r.next() * 2.0 - 1.0;
            let names = ["driftIn", "driftOut", "vibrato", "gain", "formant"];
            let c = match if n < 4 { 17 } else { r.below(20) } {
                0 => Command::Transpose { ids, by: (by * 30.0) as i32, keep: r.below(2) == 0 },
                1 => Command::Fine { ids, by: by * 80.0, to: None },
                2 => Command::Fine { ids, by: 0.0, to: Some(by * 60.0) },
                3 => Command::Perfect { ids },
                4 => Command::Original { ids },
                5 => Command::ResetCurve { ids },
                6 if r.below(10) == 0 => Command::ResetAll,
                6 | 7 => Command::Param { ids, name: names[r.below(5)].into(), by: by * 400.0, to: None },
                8 => Command::Correct { ids, amount: (by.abs() * 100.0) as i32 },
                9 => Command::ScaleQuantize { ids },
                10 => Command::Move { ids, by: (by * 30000.0) as i64, around: r.below(2) == 0 },
                11 => Command::Resize { id, edge: ["start", "end"][r.below(2)].into(), by: (by * 60000.0) as i64, around: r.below(2) == 0 },
                12 => Command::TimeQuantize { ids, around: r.below(2) == 0 },
                13 => {
                    let n = &s.project.notes[k];
                    Command::Split { id, at: n.start + (r.next() * n.len as f64) as i64 }
                }
                14 => Command::Join { ids },
                15 => Command::Track {
                    track: Track {
                        scale_root: (r.below(3) > 0).then(|| r.below(12) as u8),
                        scale: SCALES[r.below(SCALES.len())].0.into(),
                        time_quantize: ["off", "beat", "1/8", "1/16T", "bar"][r.below(5)].into(),
                        strength: r.below(101) as i32,
                        bpm: 60.0 + r.next() * 100.0,
                        first_beat: r.below(20000) as i64,
                        ..Default::default()
                    },
                },
                17 => {
                    let from = r.below(320_000) as i64;
                    Command::Draw { from, to: from + (r.below(3) * r.below(30_000)) as i64 }
                }
                18 => Command::Delete { ids },
                19 => Command::OriginalTime { ids },
                _ => Command::Propose { score: (0..10).map(|i| (i as f64 * 30000.0, 55.0 + i as f64)).collect() },
            };
            let name = format!("{c:?}").split([' ', '{']).next().unwrap().to_string();
            let before = s.project.clone();
            match s.apply(&c) {
                Ok(true) => {
                    count += 1;
                    done += 1;
                    *seen.entry(name).or_insert(0) += 1;
                    // one step back and forth
                    let after = s.project.clone();
                    assert!(s.undo());
                    assert_eq!(s.project, before, "undo of {c:?}");
                    assert!(s.redo());
                    assert_eq!(s.project, after, "redo of {c:?}");
                }
                Ok(false) => assert_eq!(s.project, before),
                Err(e) => {
                    refused += 1;
                    assert_eq!(s.project, before);
                    assert!(matches!(c, Command::Split { .. } | Command::Join { .. } | Command::Draw { .. }), "{c:?} refused: {e}");
                }
            }
            s.project.check().unwrap();
        }
        for _ in 0..count {
            assert!(s.undo());
        }
        assert!(!s.undo());
        assert_eq!(serde_json::to_string(&s.project).unwrap(), serde_json::to_string(&p0).unwrap());
    }
    assert!(done > 5000 && seen.len() == 19, "{done} done, {refused} refused, {seen:?}");
}

#[test]
fn t_m2_pitch_formulas() {
    let (a, mut p) = made(&[(60.3, 5000, 20000), (61.62, 30000, 20000)], 60000);
    let mut run = |s: &str| -> Vec<(f64, i32, f64)> {
        apply(&mut p, &a, &cmd(s)).unwrap();
        p.notes.iter().map(|n| (n.fine, n.semi, n.centre())).collect()
    };
    let v = run(r#"{"op":"perfect","ids":["n1","n2"]}"#);
    close(v[0].0, -0.3);
    close(v[1].2, 62.0);
    let v = run(r#"{"op":"original","ids":["n1","n2"]}"#);
    assert_eq!(v[0], (0.0, 0, 60.3));
    // a drag to the next lane centres the note; with `keep` its deviation stays
    let v = run(r#"{"op":"transpose","ids":["n1"],"by":2}"#);
    close(v[0].2, 62.0);
    let v = run(r#"{"op":"transpose","ids":["n2"],"by":-1,"keep":true}"#);
    close(v[1].2, 60.62);
    run(r#"{"op":"original","ids":["n1","n2"]}"#);
    let v = run(r#"{"op":"fine","ids":["n1"],"by":10}"#);
    close(v[0].2, 60.4);
    let v = run(r#"{"op":"fine","ids":["n1"],"to":-20}"#);
    close(v[0].2, 59.8);
    let v = run(r#"{"op":"fine","ids":["n1"],"by":500}"#);
    assert!(v[0].2 > 60.49 && v[0].2 < 60.5);
    run(r#"{"op":"original","ids":["n1","n2"]}"#);
    for (k, x) in [(100, 60.0), (50, 60.15), (0, 60.3)] {
        let v = run(&format!(r#"{{"op":"correct","ids":["n1"],"amount":{k}}}"#));
        close(v[0].2, x);
    }
    let t = Track { scale_root: Some(0), ..Default::default() };
    run(&format!(r#"{{"op":"track","track":{}}}"#, serde_json::to_string(&t).unwrap()));
    // C major: 61.62 is nearer D than C; the lane 62 is already in the scale
    let v = run(r#"{"op":"correct","ids":["n2"],"amount":100}"#);
    close(v[1].2, 62.0);
    run(r#"{"op":"transpose","ids":["n2"],"by":-1}"#);
    let v = run(r#"{"op":"scaleQuantize","ids":["n2"]}"#);
    close(v[1].2, 60.0); // C#: a tie goes down
}
#[test]
fn t_m2_time() {
    let (a, p0) = made(&[(60.0, 5000, 20000), (62.0, 25000, 20000), (64.0, 60000, 20000)], 100_000);
    let run = |s: &str| {
        let mut p = p0.clone();
        apply(&mut p, &a, &cmd(s)).unwrap();
        p.notes.iter().map(|n| (n.start, n.len)).collect::<Vec<_>>()
    };
    // a touching neighbour stretches with the edge; a distant one does not move
    assert_eq!(run(r#"{"op":"move","ids":["n2"],"by":3000}"#), [(5000, 23000), (28000, 20000), (60000, 20000)]);
    assert_eq!(run(r#"{"op":"resize","id":"n1","edge":"end","by":-3000}"#), [(5000, 17000), (22000, 23000), (60000, 20000)]);
    assert_eq!(run(r#"{"op":"resize","id":"n3","edge":"start","by":-3000}"#), [(5000, 20000), (25000, 20000), (57000, 23000)]);
    // a drag stops at the next note, at the shortest note, at the end of the file
    assert_eq!(run(r#"{"op":"move","ids":["n2"],"by":30000}"#)[1], (40000, 20000));
    assert_eq!(run(r#"{"op":"resize","id":"n3","edge":"end","by":-90000}"#)[2].1, 5000);
    assert_eq!(run(r#"{"op":"move","ids":["n3"],"by":90000}"#)[2], (80000, 20000));
    let mut p = p0.clone();
    p.track = Track { bpm: 120.0, time_quantize: "beat".into(), strength: 50, ..Default::default() };
    apply(&mut p, &a, &cmd(r#"{"op":"timeQuantize","ids":["n3"]}"#)).unwrap();
    assert_eq!(p.notes[2].start, 63075); // beat at 66150, half-way
    assert_eq!(p.notes[2].src0(), 60000);
}
/// 5.1b: what surrounds a moved note gives way, the held notes first.
#[test]
fn t_m2_time_around() {
    // held, held, short (0.09 s), held; a consonant (0.05 s); held; then a silence and a last note
    let (a, p0) = made(
        &[(60.0, 10_000, 20_000), (62.0, 30_000, 20_000), (64.0, 50_000, 4_000), (65.0, 54_000, 20_000), (67.0, 76_205, 20_000), (60.0, 130_000, 20_000)],
        200_000,
    );
    let at = |p: &Project| p.notes.iter().map(|n| (n.start, n.len)).collect::<Vec<_>>();
    let mv = |i: usize, by: i64| Command::Move { ids: vec![format!("n{i}")], by, around: true };
    let run = |c: &Command| {
        let mut p = p0.clone();
        apply(&mut p, &a, c).unwrap();
        p.check().unwrap();
        at(&p)
    };
    let was = at(&p0);
    // earlier: the short note goes along, the held one before it gives; after a consonant the next note grows
    let v = run(&mv(4, -6000));
    assert_eq!(v, [was[0], (30_000, 14_000), (44_000, 4_000), (48_000, 20_000), (70_205, 26_000), was[5]]);
    // once the nearest has given half of itself, the next one gives the rest
    let v = run(&mv(4, -14_000));
    assert_eq!(v[..3], [(10_000, 16_000), (26_000, 10_000), (36_000, 4_000)]);
    // the silence takes its part, and the last note stays
    let v = run(&mv(5, 9000));
    assert_eq!((v[3], v[4], v[5]), ((54_000, 29_000), (85_205, 20_000), was[5]));
    // it stops when nothing more can give, and never crosses a note
    let v = run(&mv(2, -1_000_000));
    assert_eq!(v[1].1, 20_000);
    assert!(v[0].1 == 10_000 && v[0].0 >= 2_900, "{v:?}");
    // there and back, in several gestures, leaves no trace
    let mut p = p0.clone();
    for by in [-14_000, 9_000, 9_000, -4_000] {
        apply(&mut p, &a, &mv(4, by)).unwrap();
    }
    assert_eq!(at(&p), was);
    // one note put back leaves the other where it was moved
    apply(&mut p, &a, &mv(2, 3000)).unwrap();
    apply(&mut p, &a, &mv(6, 3000)).unwrap();
    apply(&mut p, &a, &Command::OriginalTime { ids: vec!["n2".into()] }).unwrap();
    assert_eq!(at(&p)[..5], was[..5]);
    assert_eq!(at(&p)[5], (133_000, 20_000));
    apply(&mut p, &a, &cmd(r#"{"op":"resize","id":"n1","edge":"end","by":-3000}"#)).unwrap();
    apply(&mut p, &a, &Command::OriginalTime { ids: p0.notes.iter().map(|n| n.id.clone()).collect() }).unwrap();
    assert_eq!(at(&p), was);
    // an edge: the note after the consonant gives way, the consonant keeps its length
    let v = run(&cmd(r#"{"op":"resize","id":"n4","edge":"end","by":5000,"around":true}"#));
    assert_eq!((v[3], v[4]), ((54_000, 25_000), (81_205, 15_000)));
    // quantised one after the other, each start lands on its line and stays there
    let mut p = p0.clone();
    p.track = Track { bpm: 60.0, time_quantize: "1/16".into(), ..Default::default() };
    apply(&mut p, &a, &cmd(r#"{"op":"timeQuantize","ids":["n2","n4","n5","n6"],"around":true}"#)).unwrap();
    p.check().unwrap();
    assert_eq!([1, 3, 4, 5].map(|i| p.notes[i].start), [33_075, 55_125, 77_175, 132_300]);
    // two notes with one between them: it follows
    let c = Command::Move { ids: vec!["n1".into(), "n4".into()], by: 2000, around: true };
    let v = run(&c);
    assert_eq!((v[0], v[3]), ((12_000, 20_000), (56_000, 20_000)));
}
#[test]
fn t_m3_split_join() {
    let x = melody(44100.0, 1.6, &[(0.2, 0.5, 57.2), (0.8, 0.5, 59.1)]);
    let mut s = Session::new(x.clone(), 44100, None, None);
    let n = s.project.notes[0].clone();
    s.apply(&Command::Split { id: n.id.clone(), at: n.start + 9000 }).unwrap();
    assert_eq!(s.project.notes.len(), 3);
    assert!(s.render_all() == x);
    let ids: Vec<String> = s.project.notes[..2].iter().map(|n| n.id.clone()).collect();
    s.apply(&Command::Join { ids }).unwrap();
    assert_eq!(s.project.notes.len(), 2);
    assert!(s.render_all() == x);
    let j = &s.project.notes[0];
    assert_eq!((j.start, j.len, j.semi), (n.start, n.len, 0));
    assert!((j.pitch - n.pitch).abs() < 0.02 && j.offset().abs() < 1e-9);
}
#[test]
fn t_x1_midi() {
    let (a, mut p) = made(&[(60.3, 0, 22050), (61.8, 22050, 11025)], 60000);
    apply(&mut p, &a, &cmd(r#"{"op":"transpose","ids":["n1"],"by":2}"#)).unwrap();
    let hex: String = poptune_core::midi::file(&p).iter().map(|b| format!("{b:02x}")).collect();
    // header: format 1, 2 tracks, 960 per quarter; 120 bpm, 4/4; two notes on key 62 at velocity 100
    assert_eq!(
        hex,
        "4d546864000000060001000203c04d54726b0000001300ff510307a12000ff58040402180800ff2f00\
         4d54726b0000001600903e648740803e0000903e648360803e0000ff2f00"
    );
}
#[test]
fn t_x2_propose() {
    let (a, mut p) = made(&[(60.3, 5000, 20000), (61.7, 30000, 20000), (64.4, 60000, 5000)], 100_000);
    apply(&mut p, &a, &cmd(r#"{"op":"propose","score":[[5000,60],[30000,49],[50000,60]]}"#)).unwrap();
    let v: Vec<_> = p.notes.iter().map(|n| (n.lane(), n.target)).collect();
    // on the note; an octave lower in the score and a semitone off: moved; too short to move: only tuned
    assert_eq!(v, [(60, Some(60)), (61, Some(61)), (64, Some(60))]);
    assert!(p.notes.iter().all(|n| n.dev().abs() < 1e-9));
}

#[test]
fn delete_then_draw_brings_the_note_back() {
    let (a, p0) = made(&[(60.3, 4410, 22050), (62.0, 26460, 22050), (57.1, 66150, 22050)], 110_250);
    let mut p = p0.clone();
    apply(&mut p, &a, &cmd(r#"{"op":"delete","ids":["n2","n3"]}"#)).unwrap();
    assert_eq!(p.notes.len(), 1);
    // a click finds the whole sung stretch, a drag the part it covers
    apply(&mut p, &a, &cmd(r#"{"op":"draw","from":70000,"to":70000}"#)).unwrap();
    let n = &p.notes[1];
    assert_eq!((n.start, n.len, n.pitch), (66150, 22050, 57.1));
    apply(&mut p, &a, &cmd(r#"{"op":"draw","from":40000,"to":30000}"#)).unwrap();
    let n = &p.notes[1];
    assert_eq!((n.start, n.end(), n.pitch), (30000, 40000, 62.0));
    let before = p.clone();
    for (c, why) in [
        (r#"{"op":"draw","from":5000,"to":5000}"#, "already"),
        (r#"{"op":"draw","from":55000,"to":55000}"#, "no pitch"),
        (r#"{"op":"draw","from":50000,"to":64000}"#, "no pitch"),
    ] {
        let mut q = before.clone();
        assert!(apply(&mut q, &a, &cmd(c)).unwrap_err().contains(why));
    }
    // a deleted note is no longer corrected
    let mut q = p0.clone();
    apply(&mut q, &a, &cmd(r#"{"op":"transpose","ids":["n3"],"by":3}"#)).unwrap();
    apply(&mut q, &a, &cmd(r#"{"op":"delete","ids":["n3"]}"#)).unwrap();
    let mut s = Session::open(vec![0.1; 110_250], a, q, Default::default());
    assert_eq!(s.render_all(), vec![0.1; 110_250]);
}

/// Offsets around the boundary (sample 44100) of two notes, the second raised by half a semitone,
/// when the voice glides from one to the other over `glide` frames.
fn passage(a: f64, b: f64, glide: f64) -> Vec<f64> {
    let (mut an, p) = made(&[(a, 0, 44100), (b, 44100, 44100)], 88200);
    for (k, f) in an.frames.iter_mut().enumerate() {
        f.midi = a + (b - a) * ((k as f64 - 100.0) / glide + 0.5).clamp(0.0, 1.0);
        f.voiced = true;
    }
    let raw: Vec<f64> = an.frames.iter().map(|f| f.midi).collect();
    let mut p = p;
    p.notes[1].fine = 0.5;
    let mut s = Session::open(vec![0.0; 88200], an, p, Default::default());
    s.curve().iter().zip(raw).map(|(c, m)| c.unwrap() - m).collect()
}
#[test]
fn a_correction_goes_along_with_the_glide() {
    // far apart: a third of the way, a third of the correction, one frame later
    let o = passage(60.0, 64.0, 12.0);
    for k in 94..=106 {
        close(o[k + 1], 0.5 * (k as f64 - 94.0) / 12.0);
    }
    close(o[88], 0.0);
    close(o[112], 0.5);
    // a quick leap keeps a quick passage
    let o = passage(60.0, 64.0, 2.0);
    close(o[99], 0.0);
    close(o[103], 0.5);
    // the same pitch: a crossfade, nothing to follow
    let o = passage(60.0, 60.1, 12.0);
    close(o[97], 0.0);
    close(o[101], 0.25);
    close(o[104], 0.5);
    for o in [passage(60.0, 64.0, 60.0), passage(60.0, 60.6, 10.0)] {
        assert!(o.windows(2).all(|w| w[1] >= w[0] - 1e-9 && w[1] - w[0] < 0.2), "a step or a way back");
    }
}
