//! T-A1 .. T-A14 on synthetic voices (docs/spec.md 9.3)
mod common;
use common::*;
use poptune_core::command::Command;
use poptune_core::Session;

const R: f64 = 44100.0;
thread_local!(static WORLD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
fn open(x: Vec<f32>, rate: u32, lo: Option<f64>, hi: Option<f64>) -> Session {
    let mut s = Session::new(x, rate, lo, hi);
    if WORLD.get() {
        s.project.track.engine = "world".into();
    }
    s
}
fn cmd(s: &mut Session, j: &str) {
    let c: Command = serde_json::from_str(j).unwrap();
    s.apply(&c).unwrap();
}
fn all(s: &Session) -> String {
    serde_json::to_string(&s.project.notes.iter().map(|n| n.id.clone()).collect::<Vec<_>>()).unwrap()
}
/// Three notes with silence between, the middle one is the one edited.
fn song(m: f64) -> Session {
    let x = melody(R, 2.6, &[(0.2, 0.5, m - 2.0), (0.95, 0.7, m), (1.9, 0.5, m + 2.0)]);
    let s = open(x, 44100, None, None);
    assert_eq!(s.project.notes.len(), 3);
    s
}
/// Errors in cents of `y` against `want(t)`, every 20 ms in [a, b] seconds.
fn errors(y: &[f32], a: f64, b: f64, want: impl Fn(f64) -> f64) -> Vec<f64> {
    let mut e: Vec<f64> = (0..((b - a) / 0.02) as usize)
        .map(|i| {
            let t = a + 0.02 * i as f64;
            100.0 * (meter(y, R, (t * R) as usize, want(t), 0.6) - want(t)).abs()
        })
        .collect();
    e.sort_by(f64::total_cmp);
    e
}
fn q(e: &[f64], p: f64) -> f64 {
    e[((e.len() - 1) as f64 * p) as usize]
}

#[test]
fn t_a1_null() {
    let mut s = song(60.3);
    let x = s.pcm.clone();
    assert!(s.render_all().iter().zip(&x).all(|(a, b)| a.to_bits() == b.to_bits()));
    let ids = all(&s);
    cmd(&mut s, &format!(r#"{{"op":"transpose","ids":{ids},"by":3}}"#));
    assert!(s.render_all() != x);
    s.undo();
    assert!(s.render_all().iter().zip(&x).all(|(a, b)| a.to_bits() == b.to_bits()));
}
#[test]
fn t_a2_locality() {
    let mut s = song(60.3);
    let x = s.pcm.clone();
    let n = s.project.notes[1].clone();
    cmd(&mut s, &format!(r#"{{"op":"transpose","ids":["{}"],"by":2}}"#, n.id));
    let y = s.render_all();
    let first = (0..x.len()).find(|&i| x[i] != y[i]).unwrap() as f64 / R;
    let last = (0..x.len()).rev().find(|&i| x[i] != y[i]).unwrap() as f64 / R;
    let (a, b) = (n.start as f64 / R, n.end() as f64 / R);
    assert!(first > a - 0.13 && last < b + 0.13, "{a:.3}..{b:.3} changed {first:.3}..{last:.3}");
}
#[test]
fn t_a3_pitch() {
    let mut bad = vec![];
    for m in [43.3, 55.2, 60.3, 72.4] {
        for (semi, fine) in [(1i32, 0), (-1, 0), (2, 0), (-2, 0), (5, 0), (-5, 0), (12, 0), (-12, 0), (0, 30), (0, -30)] {
            let mut s = song(m);
            let n = s.project.notes[1].clone();
            cmd(&mut s, &format!(r#"{{"op":"transpose","ids":["{}"],"by":{semi},"keep":true}}"#, n.id));
            if fine != 0 {
                cmd(&mut s, &format!(r#"{{"op":"fine","ids":["{}"],"to":{fine}}}"#, n.id));
            }
            let want = s.project.notes[1].centre();
            if semi != 0 {
                assert!((want - m - semi as f64).abs() < 0.03);
            }
            let y = s.render_all();
            let e = errors(&y, 1.03, 1.57, |_| want);
            let lim = if semi.abs() == 12 { 20.0 } else { 10.0 };
            if q(&e, 0.5) > 3.0 || q(&e, 0.95) > lim {
                bad.push(format!("m {m} {semi} {fine}: median {:.1} p95 {:.1}", q(&e, 0.5), q(&e, 0.95)));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
#[test]
fn t_a5_curve() {
    let f = |t: f64| 62.0 + 0.5 * (2.0 * std::f64::consts::PI * 6.0 * t).sin();
    let x = voice(R, 1.6, |t| if (0.2..1.4).contains(&t) { (f(t), 1.0) } else { (62.0, 0.0) });
    let mut s = open(x, 44100, None, None);
    assert_eq!(s.project.notes.len(), 1);
    cmd(&mut s, r#"{"op":"param","ids":["n1"],"name":"vibrato","to":0}"#);
    let p = s.project.notes[0].pitch;
    let y = s.render_all();
    let e: Vec<f64> = (0..70).map(|i| 100.0 * meter(&y, R, ((0.45 + 0.01 * i as f64) * R) as usize, p, 0.6)).collect();
    let depth = (e.iter().cloned().fold(f64::MIN, f64::max) - e.iter().cloned().fold(f64::MAX, f64::min)) / 2.0;
    assert!(depth <= 5.0, "vibrato left: {depth}");
    let mut s = song(60.0);
    let n = s.project.notes[1].clone();
    cmd(&mut s, &format!(r#"{{"op":"param","ids":["{}"],"name":"driftIn","to":100}}"#, n.id));
    let y = s.render_all();
    let at = |t: f64| 100.0 * (meter(&y, R, (t * R) as usize, 60.5, 1.0) - 60.0);
    let mid = at(1.32);
    assert!(mid.abs() <= 5.0, "middle {mid}");
    let x = (1.02 - n.start as f64 / R) / (n.len as f64 / R);
    let want = 50.0 * (1.0 + (std::f64::consts::PI * 2.0 * x).cos());
    assert!((at(1.02) - want).abs() <= 10.0, "start {} for {want}", at(1.02));
}
/// Formant centre: the best shift of the known envelope on the harmonics' levels, semitones.
fn formant(y: &[f32], c: usize, m: f64) -> f64 {
    let env = |x: f64| -> f64 {
        VOWEL.iter().map(|(c, b)| 1.0 / (1.0 + ((x - c) / b).powi(2)).sqrt()).sum::<f64>() / (1.0 + x / 800.0)
    };
    let f0 = hz(m);
    let w = 4096usize;
    let h: Vec<(f64, f64)> = (1..)
        .map(|h| h as f64 * f0)
        .take_while(|f| *f < 4000.0)
        .map(|f| {
            let (mut re, mut im) = (0.0, 0.0);
            for i in 0..2 * w {
                let k = 0.5 - 0.5 * (std::f64::consts::PI * i as f64 / w as f64).cos();
                let a = 2.0 * std::f64::consts::PI * f * i as f64 / R;
                re += y[c - w + i] as f64 * k * a.cos();
                im += y[c - w + i] as f64 * k * a.sin();
            }
            (f, 0.5 * (re * re + im * im).ln())
        })
        .collect();
    let err = |s: f64| {
        let r: Vec<f64> = h.iter().map(|(f, l)| l - env(f / 2f64.powf(s / 12.0)).ln()).collect();
        let m = r.iter().sum::<f64>() / r.len() as f64;
        r.iter().map(|v| (v - m).abs()).sum::<f64>()
    };
    (-200..=200).map(|i| i as f64 / 20.0).min_by(|a, b| err(*a).total_cmp(&err(*b))).unwrap()
}
#[test]
fn t_a6_t_a7_formants() {
    let mut out = vec![];
    for m in [45.0, 52.0, 57.0] {
        for (semi, form, track, want) in
            [(0, 0, 0.0, 0.0), (5, 0, 0.0, 0.0), (-5, 0, 0.0, 0.0), (0, 50, 0.0, 3.0), (0, -50, 0.0, -3.0), (5, 0, 1.0, 5.0)]
        {
            let mut s = song(m);
            let id = s.project.notes[1].id.clone();
            let mut t = s.project.track.clone();
            t.formant_track = track;
            s.apply(&Command::Track { track: t }).unwrap();
            cmd(&mut s, &format!(r#"{{"op":"transpose","ids":["{id}"],"by":{semi},"keep":true}}"#));
            cmd(&mut s, &format!(r#"{{"op":"param","ids":["{id}"],"name":"formant","to":{form}}}"#));
            let y = s.render_all();
            let p = s.project.notes[1].centre();
            let f = formant(&y, (1.3 * R) as usize, p);
            let e = errors(&y, 1.05, 1.55, |_| p);
            if (f - want).abs() > 0.5 || q(&e, 0.5) > 3.0 {
                out.push(format!("m {m} semi {semi} formant {form} track {track}: {f:.2} for {want}, pitch {:.1}", q(&e, 0.5)));
            }
        }
    }
    assert!(out.is_empty(), "{out:#?}");
}
#[test]
fn t_a8_ranges() {
    let mut s = song(57.4);
    let ids = all(&s);
    cmd(&mut s, &format!(r#"{{"op":"transpose","ids":{ids},"by":-3}}"#));
    cmd(&mut s, &format!(r#"{{"op":"param","ids":{ids},"name":"gain","to":4}}"#));
    let id = s.project.notes[1].id.clone();
    cmd(&mut s, &format!(r#"{{"op":"resize","id":"{id}","edge":"end","by":6000}}"#));
    let full = s.render_all();
    let mut r = Rng(11);
    for _ in 0..200 {
        let a = r.below(full.len() - 1);
        let b = (a + 1 + r.below(20000)).min(full.len());
        let y = s.render(a, b);
        assert!(y == full[a..b], "{a}..{b}: {:?}", (0..b - a).find(|&i| y[i] != full[a + i]));
    }
}
#[test]
fn t_a10_clicks() {
    // second difference = a steep high-pass: a click stands out of a voice band-limited to 9 kHz
    let d = |y: &[f32], a: usize, b: usize| {
        (a.max(3)..b).map(|i| (y[i] - 3.0 * y[i - 1] + 3.0 * y[i - 2] - y[i - 3]).abs()).fold(0.0f32, f32::max) as f64
    };
    for by in [1, -1, 4, -4] {
        // three notes sung without a gap, the middle one moved
        let x = voice(R, 2.0, |t| {
            if !(0.1..1.9).contains(&t) {
                return (60.0, 0.0);
            }
            (57.0 + 2.0 * ((t - 0.67) / 0.05).clamp(0.0, 1.0) - 3.0 * ((t - 1.27) / 0.05).clamp(0.0, 1.0), 1.0)
        });
        let mut s = open(x.clone(), 44100, None, None);
        assert_eq!(s.project.notes.len(), 3);
        cmd(&mut s, &format!(r#"{{"op":"transpose","ids":["n2"],"by":{by}}}"#));
        cmd(&mut s, r#"{"op":"param","ids":["n2"],"name":"gain","to":6}"#);
        let y = s.render_all();
        let (a, b) = ((0.2 * R) as usize, (1.8 * R) as usize);
        let r = 20.0 * (d(&y, a, b) / d(&x, a, b)).log10();
        assert!(r <= 6.0 + 6.0, "{by}: {r:.1} dB");
    }
}
#[test]
fn t_a11_t_a14_level() {
    for by in [-5i32, -2, -1, 1, 2, 5] {
        let mut s = song(56.0);
        let id = s.project.notes[1].id.clone();
        cmd(&mut s, &format!(r#"{{"op":"transpose","ids":["{id}"],"by":{by}}}"#));
        let y = s.render_all();
        let (a, b) = ((1.0 * R) as usize, (1.6 * R) as usize);
        let d = rms_db(&y[a..b]) - rms_db(&s.pcm[a..b]);
        assert!(d.abs() <= if by.abs() <= 2 { 0.5 } else { 1.5 }, "{by}: {d:.2} dB");
    }
    let mut s = song(56.0);
    let id = s.project.notes[1].id.clone();
    cmd(&mut s, &format!(r#"{{"op":"param","ids":["{id}"],"name":"gain","to":6}}"#));
    let y = s.render_all();
    for (a, b, want) in [(0.25, 0.65, 0.0), (1.0, 1.6, 6.0), (1.95, 2.35, 0.0)] {
        let (a, b) = ((a * R) as usize, (b * R) as usize);
        let d = rms_db(&y[a..b]) - rms_db(&s.pcm[a..b]);
        assert!((d - want).abs() <= 0.1, "{d} for {want}");
    }
}
#[test]
fn t_a13_time() {
    for k in [1.2, 0.67] {
        let mut s = song(57.0);
        let n = s.project.notes[1].clone();
        let by = ((k - 1.0) * n.len as f64) as i64;
        cmd(&mut s, &format!(r#"{{"op":"resize","id":"{}","edge":"end","by":{by}}}"#, n.id));
        let m = s.project.notes[1].clone();
        assert_eq!(m.len, n.len + by);
        let y = s.render_all();
        assert_eq!(y.len(), s.pcm.len());
        let (a, b) = (m.start as f64 / R, m.end() as f64 / R);
        let e = errors(&y, a + 0.07, b - 0.07, |_| m.pitch);
        assert!(q(&e, 0.95) <= 5.0, "{k}: {e:?}");
        // it sounds to its new end and no further
        let lvl = |t: f64| rms_db(&y[((t - 0.01) * R) as usize..((t + 0.01) * R) as usize]);
        assert!(lvl(b - 0.05) > -35.0 && lvl(b + 0.06) < -60.0, "{k}: {} {}", lvl(b - 0.05), lvl(b + 0.06));
    }
}
/// After any edit, re-rendering the range `dirty` gives is enough.
#[test]
fn t_a8_partial_render() {
    let mut s = song(57.4);
    let mut heard = s.pcm.clone();
    assert_eq!(s.dirty(), Some((0, heard.len())));
    assert_eq!(s.dirty(), None);
    let steps = [
        r#"{"op":"transpose","ids":["n2"],"by":2}"#,
        r#"{"op":"param","ids":["n1"],"name":"gain","to":5}"#,
        r#"{"op":"param","ids":["n3"],"name":"vibrato","to":0}"#,
        r#"{"op":"resize","id":"n2","edge":"end","by":-4000}"#,
        r#"{"op":"param","ids":["n2"],"name":"formant","to":40}"#,
        r#"{"op":"move","ids":["n1"],"by":-2000}"#,
        r#"{"op":"param","ids":["n2"],"name":"driftOut","to":-150}"#,
        r#"{"op":"fine","ids":["n3"],"to":20}"#,
        "undo", "undo", "undo", "undo", "undo", "undo", "undo", "undo",
    ];
    for c in steps {
        if c == "undo" {
            assert!(s.undo());
        } else {
            cmd(&mut s, c);
        }
        let (a, b) = s.dirty().unwrap_or((0, 0));
        assert!(b - a < heard.len() * 3 / 4, "{c}: {a}..{b}");
        heard[a..b].copy_from_slice(&s.render(a, b));
        assert!(heard == s.render_all(), "{c}");
    }
    assert!(heard == s.pcm);
}
/// The same promises with the voice model as the engine.
mod world {
    #[test]
    fn t_a1_null() {
        super::WORLD.set(true);
        super::t_a1_null();
    }
    #[test]
    fn t_a2_locality() {
        super::WORLD.set(true);
        super::t_a2_locality();
    }
    #[test]
    fn t_a3_pitch() {
        super::WORLD.set(true);
        super::t_a3_pitch();
    }
    #[test]
    fn t_a5_curve() {
        super::WORLD.set(true);
        super::t_a5_curve();
    }
    #[test]
    fn t_a6_t_a7_formants() {
        super::WORLD.set(true);
        super::t_a6_t_a7_formants();
    }
    #[test]
    fn t_a8_ranges() {
        super::WORLD.set(true);
        super::t_a8_ranges();
    }
    #[test]
    fn t_a10_clicks() {
        super::WORLD.set(true);
        super::t_a10_clicks();
    }
    #[test]
    fn t_a11_t_a14_level() {
        super::WORLD.set(true);
        super::t_a11_t_a14_level();
    }
    #[test]
    fn t_a13_time() {
        super::WORLD.set(true);
        super::t_a13_time();
    }
    #[test]
    fn t_a8_partial_render() {
        super::WORLD.set(true);
        super::t_a8_partial_render();
    }
}
