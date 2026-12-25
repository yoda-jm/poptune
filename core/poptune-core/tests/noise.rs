//! T-N1 .. T-N4 (docs/spec.md 9.1): breaths and sibilants.
mod common;
use common::*;
use poptune_core::command::Command;
use poptune_core::{Project, Session};

const R: f64 = 44100.0;

/// Sung 0.2-1.0, an "s" 1.0-1.1, sung 1.1-1.9, a breath 2.1-2.5, sung 2.6-3.2, over a faint background.
fn take() -> Vec<f32> {
    let sung = |t: f64| (0.2..1.0).contains(&t) || (1.1..1.9).contains(&t) || (2.6..3.2).contains(&t);
    let mut x = voice(R, 3.5, |t| (57.0, if sung(t) { 1.0 } else { 0.0 }));
    let w = white(x.len(), -20.0, 11);
    let bg = white(x.len(), -80.0, 12);
    let (mut lo, mut prev, mut smooth) = (0.0f32, 0.0f32, 0.0f32);
    for i in 0..x.len() {
        let t = i as f64 / R;
        // high-passed for the "s"; between about 1 and 3 kHz for the breath
        let hiss = w[i] - prev;
        prev = w[i];
        smooth += 0.25 * (w[i] - smooth);
        lo += 0.12 * (smooth - lo);
        x[i] += bg[i];
        if (1.0..1.1).contains(&t) {
            x[i] += 0.5 * hiss;
        } else if (2.1..2.5).contains(&t) {
            x[i] += 0.5 * (smooth - lo);
        }
    }
    x
}
fn near(z: &poptune_core::Noise, a: f64, b: f64) -> bool {
    let (s, e) = (z.start as f64 / R, (z.start + z.len) as f64 / R);
    (s - a).abs() <= 0.03 && (e - b).abs() <= 0.03
}

#[test]
fn t_n1_found_and_named() {
    let s = Session::new(take(), 44100, None, None);
    let z = s.project.noises.as_ref().unwrap();
    assert_eq!(z.len(), 2, "{z:?}");
    assert!(z[0].kind == "sibilant" && near(&z[0], 1.0, 1.1), "{z:?}");
    assert!(z[1].kind == "breath" && near(&z[1], 2.1, 2.5), "{z:?}");
    // silence, and a voice alone
    assert!(Session::new(vec![0.0; 44100], 44100, None, None).project.noises.unwrap().is_empty());
    assert!(Session::new(voice(R, 1.0, |_| (60.0, 1.0)), 44100, None, None).project.noises.unwrap().is_empty());
}

#[test]
fn t_n2_left_alone_by_the_correction() {
    let x = take();
    for engine in ["psola", "world"] {
        let mut s = Session::new(x.clone(), 44100, None, None);
        s.project.track.engine = engine.into();
        let ids = s.project.notes.iter().map(|n| n.id.clone()).collect();
        s.apply(&Command::Transpose { ids, by: 3, keep: false }).unwrap();
        let y = s.render_all();
        for z in s.project.noises.clone().unwrap() {
            // but for the last period of the voice on each side
            let (a, b) = (z.start as usize + 1000, (z.start + z.len) as usize - 1000);
            let d = (a..b).map(|i| (x[i] - y[i]).abs()).fold(0.0, f32::max);
            assert!(d < 1e-5, "{engine} {}: {d}", z.kind);
        }
    }
}

#[test]
fn t_n3_level() {
    let x = take();
    let mut s = Session::new(x.clone(), 44100, None, None);
    s.dirty();
    let z = s.project.noises.clone().unwrap();
    assert!(s.apply(&Command::Noise { kind: Some("breath".into()), at: None, by: 0.0, to: Some(-12.0) }).unwrap());
    let (a, b) = s.dirty().unwrap();
    assert!(a as i64 > z[1].start - 500 && (b as i64) < z[1].start + z[1].len + 500);
    let y = s.render_all();
    let g = 10f32.powf(-12.0 / 20.0);
    for (i, (x, y)) in x.iter().zip(&y).enumerate() {
        let t = i as i64;
        if t < z[1].start - 230 || t > z[1].start + z[1].len + 230 {
            assert_eq!(x, y);
        } else if t > z[1].start + 230 && t < z[1].start + z[1].len - 230 {
            assert!((x * g - y).abs() < 1e-6);
        }
    }
    // one alone, on top of the rest
    s.apply(&Command::Noise { kind: None, at: Some(z[0].start), by: 40.0, to: None }).unwrap();
    let gains = |s: &Session| s.project.noises.iter().flatten().map(|z| z.gain).collect::<Vec<_>>();
    assert_eq!(gains(&s), [30.0, -12.0]);
    s.undo();
    assert_eq!(gains(&s), [0.0, -12.0]);
    // it follows the notes around it
    let id = s.project.notes.last().unwrap().id.clone();
    s.apply(&Command::Move { ids: vec![id], by: 4410, around: false }).unwrap();
    let (a, b) = s.noise_spans()[1];
    assert!(a >= z[1].start && b > z[1].start + z[1].len - 10, "{a} {b}");
    s.apply(&Command::ResetAll).unwrap();
    assert_eq!(gains(&s), [0.0, 0.0]);
}

/// A project saved before the breaths were looked for sounds the same and says the same.
#[test]
fn t_n4_older_projects() {
    let x = take();
    let mut new = Session::new(x.clone(), 44100, None, None);
    let mut v = serde_json::to_value(&new.project).unwrap();
    v.as_object_mut().unwrap().remove("noises");
    let old: Project = serde_json::from_value(v.clone()).unwrap();
    assert!(old.noises.is_none());
    let mut s = Session::open(x, new.analysis.clone(), old, Default::default());
    assert_eq!(serde_json::to_value(&s.project).unwrap(), v);
    assert_eq!(s.render_all(), new.render_all());
    // no level to change
    assert!(!s.apply(&Command::Noise { kind: Some("breath".into()), at: None, by: -6.0, to: None }).unwrap());
    // asked for: found, without touching the notes, and undone as any edit, also after a save
    let notes = s.project.notes.clone();
    assert!(s.apply(&Command::FindNoises).unwrap());
    assert_eq!(s.project.noises, new.project.noises);
    assert_eq!(s.project.notes, notes);
    s.history = serde_json::from_str(&serde_json::to_string(&s.history).unwrap()).unwrap();
    s.undo();
    assert!(s.project.noises.is_none());
    s.history = serde_json::from_str(&serde_json::to_string(&s.history).unwrap()).unwrap();
    s.redo();
    assert_eq!(s.project.noises.as_ref().unwrap().len(), 2);
}
