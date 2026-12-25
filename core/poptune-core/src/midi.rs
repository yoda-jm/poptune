//! Notes as a standard MIDI file (C-90).

use crate::dsp::{median, round_up};
use crate::model::Project;

const TPQ: f64 = 960.0;

fn var(out: &mut Vec<u8>, mut v: u32) {
    let mut b = vec![(v & 0x7f) as u8];
    while v > 0x7f {
        v >>= 7;
        b.push((v & 0x7f) as u8 | 0x80);
    }
    b.reverse();
    out.extend(b);
}
fn track(events: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut body = vec![];
    let mut now = 0;
    for (t, e) in events {
        var(&mut body, t - now);
        now = *t;
        body.extend(e);
    }
    body.extend([0, 0xff, 0x2f, 0]);
    let mut out = b"MTrk".to_vec();
    out.extend((body.len() as u32).to_be_bytes());
    out.extend(body);
    out
}

pub fn file(p: &Project) -> Vec<u8> {
    let mut out = b"MThd".to_vec();
    out.extend(6u32.to_be_bytes());
    for v in [1u16, 2, TPQ as u16] {
        out.extend(v.to_be_bytes());
    }
    let us = round_up(60e6 / p.track.bpm) as u32;
    let mut tempo = vec![0xff, 0x51, 3];
    tempo.extend(&us.to_be_bytes()[1..]);
    let den = p.track.meter[1].max(1).ilog2() as u8;
    out.extend(track(&[(0, tempo), (0, vec![0xff, 0x58, 4, p.track.meter[0] as u8, den, 24, 8])]));
    let tick = |s: i64| {
        round_up((s - p.track.first_beat).max(0) as f64 / p.audio.rate as f64 * p.track.bpm / 60.0 * TPQ) as u32
    };
    let mut es: Vec<f64> = p.notes.iter().map(|n| n.energy).collect();
    let med = if es.is_empty() { 0.0 } else { median(&mut es) };
    let mut ev: Vec<(u32, Vec<u8>)> = vec![];
    for n in &p.notes {
        let key = n.lane().clamp(0, 127) as u8;
        let vel = round_up(100.0 + 2.0 * (n.energy + n.gain - med)).clamp(1.0, 127.0) as u8;
        let (a, b) = (tick(n.start), tick(n.end()));
        if b > a {
            ev.push((a, vec![0x90, key, vel]));
            ev.push((b, vec![0x80, key, 0]));
        }
    }
    ev.sort_by_key(|(t, e)| (*t, e[0]));
    out.extend(track(&ev));
    out
}
