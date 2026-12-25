//! The plugin without a host: blocks go through it as a host would send them.
#[path = "../../../core/poptune-core/tests/common/mod.rs"]
mod common;
use common::*;
use poptune_core::command::Command;
use poptune_plugin::engine::*;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::Duration;

const RATE: u32 = 48000;
struct Rig {
    s: Arc<Shared>,
    p: Player,
    w: Worker,
}
fn rig(name: &str) -> Rig {
    let root = std::env::var("POPTUNE_TMP").map(Into::into).unwrap_or(std::env::temp_dir());
    let (s, p, w) = make(root.join("poptune-plugin").join(name));
    Rig { s, p, w }
}
/// Four notes with rests, 4 s, silence around, 24-bit values.
fn song() -> Vec<f32> {
    let v = voice(RATE as f64, 5.0, |t| {
        let k = t - 0.5;
        if !(0.0..4.0).contains(&k) || k.fract() > 0.8 {
            return (60.0, 0.0);
        }
        let edge = (k.fract() / 0.03).min((0.8 - k.fract()) / 0.03).min(1.0);
        ([57.2, 59.0, 60.3, 62.1][k as usize], edge)
    });
    v.iter().map(|x| (x * 8388608.0).round() / 8388608.0).collect()
}
impl Rig {
    fn turn(&mut self) {
        self.w.turn(Duration::ZERO);
    }
    fn stop(&mut self) {
        self.p.process(&mut [&mut [0f32; 256]], Host { rate: RATE, ..Default::default() });
        self.turn();
        self.turn();
    }
    /// plays `x`, lying at `at`, from `from` to `to`
    fn play(&mut self, x: &[f32], at: i64, from: i64, to: i64, block: usize) -> Vec<f32> {
        let mut out = vec![];
        let mut pos = from;
        while pos < to {
            let n = block.min((to - pos) as usize);
            let mut b: Vec<f32> = (0..n as i64).map(|i| x.get((pos + i - at) as usize).copied().unwrap_or(0.0)).collect();
            self.p.process(&mut [&mut b], Host { playing: true, pos, rate: RATE, grid: Some(Grid { bpm: 100.0, meter: [3, 4], zero: 0 }) });
            out.extend(b);
            pos += n as i64;
            self.turn();
        }
        out
    }
    fn capture(&mut self, x: &[f32], at: i64, from: i64, to: i64) {
        self.s.send(Msg::Arm);
        self.turn();
        let y = self.play(x, at, from, to, 1024);
        assert_eq!(y, (from..to).map(|i| x.get((i - at) as usize).copied().unwrap_or(0.0)).collect::<Vec<_>>(), "nothing changes while capturing");
        self.stop();
    }
    fn edit(&mut self, c: Command) {
        self.s.send(Msg::Edit(c));
        self.turn();
    }
    fn ids(&self) -> Vec<String> {
        self.s.view.load().notes.iter().map(|n| n.id.clone()).collect()
    }
}
const AT: i64 = 96000;
fn end(x: &[f32]) -> i64 {
    AT + x.len() as i64
}

#[test]
fn capture_then_play() {
    let x = song();
    let mut r = rig("play");
    r.capture(&x, AT, 0, end(&x) + 5000);
    let v = r.s.view.load_full();
    assert_eq!((v.state, v.notes.len()), (State::Ready, 4));
    assert_eq!((v.track.bpm, v.track.meter, v.track.first_beat), (100.0, [3, 4], -v.start));
    // no edit: the same samples, from anywhere, in any block size
    for (from, block) in [(0, 1024), (AT + 31111, 64), (AT + 99999, 777), (AT + 60000, 4096)] {
        let y = r.play(&x, AT, from, end(&x), block);
        let want: Vec<f32> = (from..end(&x)).map(|i| x.get((i - AT) as usize).copied().unwrap_or(0.0)).collect();
        assert_eq!(y, want, "from {from} by {block}");
        r.stop();
    }
    // one note up: exactly what the core renders, at its place
    let id = r.ids()[1].clone();
    r.edit(Command::Transpose { ids: vec![id], by: 2, keep: false });
    let p = r.s.play.load_full();
    let y = r.play(&x, AT, 0, end(&x), 512);
    let ramp = 240;
    let a = p.start as usize + ramp;
    assert_eq!(&y[a..a + p.out.len() - 2 * ramp], &p.out[ramp..p.out.len() - ramp]);
    assert_ne!(p.out, *p.orig);
    assert!(!r.s.differs.load(Relaxed));
    // back to the sound that comes in
    r.s.original.store(true, Relaxed);
    r.stop();
    assert_eq!(r.play(&x, AT, AT, end(&x), 512), x);
    r.s.original.store(false, Relaxed);
    // undo
    r.s.send(Msg::Undo(true));
    r.stop();
    assert_eq!(r.play(&x, AT, AT, end(&x), 512), x);
}

#[test]
fn what_changes_in_the_host() {
    let x = song();
    let mut r = rig("host");
    r.capture(&x, AT, 0, end(&x) + 5000);
    let ids = r.ids();
    r.edit(Command::Transpose { ids, by: 3, keep: false });
    let full = r.play(&x, AT, AT, end(&x), 512);
    r.stop();
    // a level set before the plugin is kept
    let half: Vec<f32> = x.iter().map(|v| v * 0.5).collect();
    let y = r.play(&half, AT, AT, end(&x), 512);
    let worst = y.iter().zip(&full).map(|(a, b)| (a - 0.5 * b).abs()).fold(0.0, f32::max);
    assert!(worst < 1e-3, "{worst}");
    assert!(!r.s.differs.load(Relaxed));
    r.stop();
    // the region moved: its own sound comes out, and it is said
    let y = r.play(&x, AT + 20000, AT, end(&x), 512);
    let own: Vec<f32> = (0..x.len()).map(|i| if i >= 20000 { x[i - 20000] } else { 0.0 }).collect();
    let same = y.iter().zip(&own).filter(|(a, b)| a == b).count() as f64 / y.len() as f64;
    assert!(same > 0.75, "{same}");
    r.stop();
    // taken again at its new place, the corrections come back
    r.capture(&x, AT + 20000, 0, end(&x) + 25000);
    let v = r.s.view.load_full();
    assert!(v.notes.iter().all(|n| n.semi == 3), "{:?}", v.notes);
    assert_eq!(r.play(&x, AT + 20000, AT + 20000, end(&x) + 20000, 512), full);
    // the region is gone: silence
    r.stop();
    let y = r.play(&[], AT, AT + 60000, end(&x), 512);
    assert!(y[1024..].iter().all(|v| *v == 0.0));
}

#[test]
fn piece_by_piece() {
    let x = song();
    let mut r = rig("pieces");
    let cut = AT + 24000 + 48000 * 2 - 3000;
    r.capture(&x, AT, 0, cut);
    assert_eq!(r.ids().len(), 2);
    let ids = r.ids();
    r.edit(Command::Transpose { ids, by: 2, keep: false });
    r.capture(&x, AT, cut, end(&x) + 5000);
    let v = r.s.view.load_full();
    assert_eq!(v.notes.iter().map(|n| n.semi).collect::<Vec<_>>(), [2, 2, 0, 0]);
    // all of it again: nothing is lost
    r.capture(&x, AT, 0, end(&x) + 5000);
    assert_eq!(r.s.view.load().notes, v.notes);
}

#[test]
fn kept_in_the_session() {
    let x = song();
    let mut r = rig("kept");
    r.capture(&x, AT, 0, end(&x) + 5000);
    let ids = r.ids();
    r.edit(Command::Transpose { ids, by: -2, keep: false });
    let want = r.play(&x, AT, AT, end(&x), 512);
    let text = serde_json::to_string(&*r.s.saved.lock().unwrap()).unwrap();
    assert!(text.len() < 20000, "{}", text.len());
    let mut q = rig("kept");
    q.s.restore(serde_json::from_str(&text).unwrap());
    q.turn();
    assert_eq!(q.s.view.load().state, State::Ready);
    assert_eq!(q.play(&x, AT, AT, end(&x), 512), want);
    q.s.send(Msg::Undo(true));
    q.turn();
    q.stop();
    assert_eq!(q.play(&x, AT, AT, end(&x), 512), x);
    // on another computer: said, then one capture gives the corrections back
    let mut q = rig(&format!("elsewhere-{}", std::process::id()));
    q.s.restore(serde_json::from_str(&text).unwrap());
    q.turn();
    assert_eq!(q.s.view.load().state, State::Missing);
    assert_eq!(q.play(&x, AT, AT, end(&x), 512), x);
    q.stop();
    q.capture(&x, AT, 0, end(&x) + 5000);
    assert_eq!(q.play(&x, AT, AT, end(&x), 512), want);
}

/// A breath of 180 ms in the third rest.
fn with_breath() -> Vec<f32> {
    let mut x = song();
    let w = white(x.len(), -20.0, 3);
    let (mut a, mut b, mut c) = (0.0f32, 0.0f32, 0.0f32);
    for i in 0..x.len() {
        c += 0.2 * (w[i] - c);
        a += 0.2 * (c - a);
        b += 0.12 * (a - b);
        x[i] += 0.0005 * w[i];
        if (0.5 + 2.805..0.5 + 2.985).contains(&(i as f64 / RATE as f64)) {
            x[i] += 0.5 * (a - b);
        }
    }
    x
}

#[test]
fn breaths_and_older_sessions() {
    let x = with_breath();
    let mut r = rig("breaths");
    r.capture(&x, AT, 0, end(&x) + 5000);
    let v = r.s.view.load_full();
    let z = v.noises.clone().unwrap();
    assert!(z.len() == 1 && z[0].kind == "breath" && v.noise_spans == [(z[0].start, z[0].start + z[0].len)], "{z:?}");
    assert_eq!(r.play(&x, AT, AT, end(&x), 512), x, "found, not changed");
    r.stop();
    let level = |to| Command::Noise { kind: Some("breath".into()), at: None, by: 0.0, to: Some(to) };
    r.edit(level(-20.0));
    let y = r.play(&x, AT, AT, end(&x), 512);
    let m = (v.start - AT + z[0].start + z[0].len / 2) as usize;
    let rms = |v: &[f32]| (v.iter().map(|v| v * v).sum::<f32>()).sqrt();
    let k = rms(&y[m - 1000..m + 1000]) / rms(&x[m - 1000..m + 1000]);
    assert!((k - 0.1).abs() < 0.001, "{k}");
    r.stop();
    // a session of the first version: neither the breaths nor the name of the detector, and other notes
    let mut old = serde_json::to_value(&*r.s.saved.lock().unwrap()).unwrap();
    old.as_object_mut().unwrap().remove("detector");
    old["project"].as_object_mut().unwrap().remove("noises");
    old["project"]["notes"].as_array_mut().unwrap().remove(1);
    old["history"] = serde_json::json!({});
    let mut q = rig("breaths");
    q.s.restore(serde_json::from_value(old).unwrap());
    q.turn();
    let v = q.s.view.load_full();
    assert_eq!((v.state, v.notes.len(), &v.noises), (State::Ready, 3, &None));
    assert_eq!(q.play(&x, AT, AT, end(&x), 512), x);
    q.stop();
    q.edit(Command::FindNoises);
    let v = q.s.view.load_full();
    assert_eq!((v.notes.len(), v.noises.as_ref()), (3, Some(&z)));
}

/// Not a check: how long a four-minute take takes. cargo test --release -- --ignored --nocapture
#[test]
#[ignore]
fn how_long() {
    let one = song();
    let x: Vec<f32> = one.iter().cycle().take(one.len() * 48).copied().collect();
    let mut r = rig(&format!("long-{}", std::process::id()));
    let t = std::time::Instant::now();
    r.capture(&x, AT, 0, end(&x) + 5000);
    println!("capture and notes {:?}", t.elapsed());
    let ids = r.ids();
    let t = std::time::Instant::now();
    r.edit(Command::Transpose { ids: vec![ids[5].clone()], by: 1, keep: false });
    println!("one note {:?}", t.elapsed());
    let t = std::time::Instant::now();
    r.edit(Command::Perfect { ids });
    println!("every note {:?}", t.elapsed());
    let saved = r.s.saved.lock().unwrap().clone();
    let mut q = rig(&format!("long-{}", std::process::id()));
    q.s.restore(saved);
    let t = std::time::Instant::now();
    q.turn();
    println!("opened again {:?}", t.elapsed());
}
