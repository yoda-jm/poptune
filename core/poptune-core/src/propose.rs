//! Notes + written score = proposed corrections (docs/spec.md 8): the rule of PopRecord's `flex.ts`.

use crate::dsp::round_up;
use crate::model::Note;

/// `score`: onsets [sample, MIDI], each lasting until the next (4 s at most).
pub fn score_v1(notes: &mut [Note], score: &[(f64, f64)], rate: f64) {
    let mut sc = score.to_vec();
    sc.sort_by(|a, b| a.0.total_cmp(&b.0));
    if sc.is_empty() {
        return;
    }
    let slack = round_up(0.15 * rate);
    for n in notes {
        let (s, e) = (n.start as f64, n.end() as f64);
        let mut best: Option<f64> = None;
        for (i, &(a, w)) in sc.iter().enumerate() {
            let b = sc.get(i + 1).map_or(f64::INFINITY, |x| x.0).min(a + 4.0 * rate);
            if b.min(e + slack) <= a.max(s - slack) {
                continue;
            }
            let w = w + 12.0 * round_up((n.pitch - w) / 12.0);
            if best.is_none_or(|b| (w - n.pitch).abs() < (b - n.pitch).abs()) {
                best = Some(w);
            }
        }
        let near = round_up(n.pitch);
        n.fine = near - n.pitch;
        n.target = best.map(|b| b as i32);
        n.semi = match best {
            Some(t) if n.len as f64 >= 0.2 * rate && (t - n.pitch).abs() >= 0.6 => (t - near) as i32,
            _ => 0,
        };
    }
}
