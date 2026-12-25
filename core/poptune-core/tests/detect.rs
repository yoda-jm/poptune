//! T-D1 .. T-D7 (docs/spec.md 9.1)
mod common;
use common::*;
use poptune_core::analyse;

fn curve(a: &poptune_core::Analysis, k0: usize, k1: usize, want: impl Fn(f64) -> f64) -> (f64, f64, usize) {
    let mut e: Vec<f64> = vec![];
    let mut lost = 0;
    for k in k0..k1 {
        if a.frames[k].voiced {
            e.push(100.0 * (a.frames[k].midi - want(k as f64 / 100.0)).abs());
        } else {
            lost += 1;
        }
    }
    e.sort_by(f64::total_cmp);
    (e[e.len() / 2], e[e.len() - 1], lost)
}

#[test]
fn t_d1_steady_tones() {
    for rate in [44100u32, 48000] {
        for i in 0..16 {
            let m = 40.0 + i as f64 * 44.0 / 15.0;
            for (kind, db) in [(0, -6.0), (1, -6.0), (1, -30.0), (2, -12.0)] {
                let r = rate as f64;
                let mut x = if kind == 0 { sine(r, 0.8, m, 0.5) } else { voice(r, 0.8, |_| (m, 1.0)) };
                let g = 10f64.powf((db - rms_db(&x)) / 20.0) as f32;
                x.iter_mut().for_each(|v| *v *= g);
                if kind == 2 {
                    let n = pink(x.len(), db - 30.0, 7);
                    x.iter_mut().zip(n).for_each(|(v, n)| *v += n);
                }
                let a = analyse(&x, rate, None, None);
                let (med, worst, lost) = curve(&a, 5, 75, |_| m);
                assert!(med <= 2.0 && worst <= 10.0 && lost == 0, "{rate} {m:.1} kind {kind}: {med:.2} {worst:.2} lost {lost}");
            }
        }
    }
}
#[test]
fn t_d2_vibrato() {
    let f = |t: f64| 62.0 + 0.5 * (2.0 * std::f64::consts::PI * 6.0 * t).sin();
    let a = analyse(&voice(44100.0, 2.0, |t| (f(t), 1.0)), 44100, None, None);
    let v: Vec<f64> = (20..180).map(|k| a.frames[k].midi).collect();
    let depth = (v.iter().cloned().fold(f64::MIN, f64::max) - v.iter().cloned().fold(f64::MAX, f64::min)) / 2.0;
    assert!((depth - 0.5).abs() <= 0.05, "depth {depth}");
    let up = (1..v.len()).filter(|&i| v[i - 1] < 62.0 && v[i] >= 62.0).count() as f64;
    assert!((up / 1.6 - 6.0).abs() <= 0.7, "crossings {up}");
    assert_eq!(a.notes.len(), 1);
}
#[test]
fn t_d3_glide() {
    let f = |t: f64| 50.0 + 12.0 * ((t - 0.3) / 0.5).clamp(0.0, 1.0);
    let a = analyse(&voice(44100.0, 1.1, |t| (f(t), 1.0)), 44100, None, None);
    let e: Vec<f64> = (30..80).map(|k| 100.0 * (a.frames[k].midi - f(k as f64 / 100.0)).abs()).collect();
    let good = e.iter().filter(|&&v| v <= 15.0).count();
    assert!(good as f64 >= 0.95 * e.len() as f64, "{e:?}");
    assert!(e.iter().all(|&v| v < 600.0));
}
#[test]
fn t_d4_silence_and_noise() {
    let a = analyse(&vec![0.0; 44100], 44100, None, None);
    assert!(a.notes.is_empty() && a.frames.iter().all(|f| !f.voiced));
    let a = analyse(&white(88200, -30.0, 3), 44100, None, None);
    let v = a.frames.iter().filter(|f| f.voiced).count();
    assert!(a.notes.is_empty() && v <= a.frames.len() / 100, "{v} voiced, {} notes", a.notes.len());
}
#[test]
fn t_d5_melody() {
    let ps = [60.0, 62.0, 64.0, 65.0, 67.0, 65.0, 64.0, 60.0, 55.0, 59.0, 72.0, 71.0];
    let ns: Vec<_> = ps.iter().enumerate().map(|(i, &p)| (0.2 + 0.32 * i as f64, 0.30, p + 0.13)).collect();
    let a = analyse(&melody(44100.0, 4.3, &ns), 44100, None, None);
    assert_eq!(a.notes.len(), 12);
    for (n, w) in a.notes.iter().zip(&ns) {
        let d = n.start as f64 / 44100.0 - w.0;
        assert!((-0.012..=0.022).contains(&d), "start off by {d:.3}");
        assert!((n.pitch - w.2).abs() <= 0.05, "{} for {}", n.pitch, w.2);
    }
}
#[test]
fn t_d6_repeated_note() {
    let x = voice(44100.0, 1.5, |t| {
        let d = [0.5f64, 1.0].iter().map(|c| (t - c).abs()).fold(9.0, f64::min);
        (57.0, 1.0 - 0.5 * (0.5 + 0.5 * (std::f64::consts::PI * (d / 0.045).min(1.0)).cos()) * 1.6)
    });
    let a = analyse(&x, 44100, None, None);
    assert_eq!(a.notes.len(), 3, "{:?}", a.notes.iter().map(|n| (n.start, n.len)).collect::<Vec<_>>());
}
#[test]
fn t_d7_glide_between_two_notes() {
    let x = voice(44100.0, 1.2, |t| (57.0 + 2.0 * ((t - 0.57) / 0.06).clamp(0.0, 1.0), 1.0));
    let a = analyse(&x, 44100, None, None);
    assert_eq!(a.notes.len(), 2);
    assert!(a.notes[0].slur);
    assert!((a.notes[1].start as f64 / 44100.0 - 0.6).abs() <= 0.02, "{}", a.notes[1].start);
}

/// Found on a real bass on 2026-12-25: a leap of an octave down kept the pitch of the note before it.
#[test]
fn octave_leaps_stay() {
    for (first, second) in [(70.4, 58.4), (58.4, 70.4)] {
        let x = melody(48000.0, 1.6, &[(0.2, 0.5, first), (0.7, 0.6, second)]);
        let a = poptune_core::analyse(&x, 48000, None, None);
        for (t, m) in [(0.4, first), (0.65, first), (0.75, second), (1.0, second), (1.25, second)] {
            let f = a.frames[(t * 100.0) as usize];
            assert!(f.voiced && (f.midi - m).abs() < 0.1, "{t}: {f:?}");
        }
        assert_eq!(a.notes.len(), 2);
    }
}
/// The same note sung again through an "n": no change of pitch, hardly a dip, but the spectrum closes and opens.
#[test]
fn t_d8_consonant_in_a_held_note() {
    let mut x = voice(44100.0, 1.6, |t| (57.0, if (0.2..1.4).contains(&t) { 1.0 } else { 0.0 }));
    let mut low = [0.0f32; 4];
    for i in 0..x.len() {
        let mut v = x[i];
        for l in &mut low {
            *l += 0.08 * (v - *l);
            v = *l;
        }
        let d = ((i as f32 / 44100.0 - 0.77).abs() - 0.03).max(0.0) / 0.01;
        let k = 1.0 - d.min(1.0);
        x[i] += k * (3.4 * v - x[i]);
    }
    let a = analyse(&x, 44100, None, None);
    let l: Vec<f64> = a.frames[60..100].iter().map(|f| f.level).collect();
    let dip = l.iter().cloned().fold(f64::MIN, f64::max) - l.iter().cloned().fold(f64::MAX, f64::min);
    assert!(dip < 3.0, "the level says it already: {dip}");
    assert_eq!(a.notes.len(), 2, "{:?}", a.notes.iter().map(|n| (n.start, n.len)).collect::<Vec<_>>());
    assert!((a.notes[1].start as f64 / 44100.0 - 0.8).abs() <= 0.03, "{}", a.notes[1].start);
}
/// The voice gets softer and louder again, slowly, on the same vowel: one note.
#[test]
fn t_d9_swell() {
    let x = voice(44100.0, 1.6, |t| (57.0, 1.0 - 0.4 * (-((t - 0.8) / 0.08f64).powi(2)).exp()));
    let a = analyse(&x, 44100, None, None);
    assert_eq!(a.notes.len(), 1, "{:?}", a.notes.iter().map(|n| (n.start, n.len)).collect::<Vec<_>>());
}
