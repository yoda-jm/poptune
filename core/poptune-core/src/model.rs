//! Data model (docs/spec.md 3 and 8). `Analysis` is PopRecord's `FlexAnalysis`; the extra fields of `Note` are optional.

use crate::dsp::round_up;
use serde::{Deserialize, Serialize};

/// Pitch written on an unvoiced frame (the value Logic writes).
pub const UNVOICED_MIDI: f64 = 69.0392990112;
/// Shortest note, seconds.
pub const MIN_NOTE: f64 = 0.040;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub level: f64,
    pub midi: f64,
    pub voiced: bool,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}
fn is_zero_i(v: &i32) -> bool {
    *v == 0
}
fn hundred() -> i32 {
    100
}
fn is_hundred(v: &i32) -> bool {
    *v == 100
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// where it sounds in the output, samples
    pub start: i64,
    pub len: i64,
    /// the part of the source it is made of; absent = same as start, len
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src_start: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub src_len: Option<i64>,
    pub pitch: f64,
    pub energy: f64,
    pub score: f64,
    pub slur: bool,
    #[serde(default)]
    pub fine: f64,
    #[serde(default)]
    pub semi: i32,
    #[serde(default)]
    pub target: Option<i32>,
    #[serde(default, skip_serializing_if = "is_zero_i")]
    pub drift_in: i32,
    #[serde(default, skip_serializing_if = "is_zero_i")]
    pub drift_out: i32,
    #[serde(default = "hundred", skip_serializing_if = "is_hundred")]
    pub vibrato: i32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gain: f64,
    #[serde(default, skip_serializing_if = "is_zero_i")]
    pub formant: i32,
    #[serde(default, skip_serializing_if = "is_zero_i")]
    pub corr: i32,
}

impl Note {
    pub fn src0(&self) -> i64 {
        self.src_start.unwrap_or(self.start)
    }
    pub fn srcl(&self) -> i64 {
        self.src_len.unwrap_or(self.len)
    }
    pub fn src1(&self) -> i64 {
        self.src0() + self.srcl()
    }
    pub fn end(&self) -> i64 {
        self.start + self.len
    }
    /// New centre, MIDI.
    pub fn centre(&self) -> f64 {
        self.pitch + self.fine + self.semi as f64
    }
    pub fn lane(&self) -> i32 {
        round_up(self.centre()) as i32
    }
    /// Deviation from the lane, cents.
    pub fn dev(&self) -> f64 {
        100.0 * (self.centre() - self.lane() as f64)
    }
    /// Set the whole offset (fine + semi) and normalise it.
    pub fn set_offset(&mut self, o: f64) {
        let semi = round_up(self.pitch + o) - round_up(self.pitch);
        self.semi = semi as i32;
        self.fine = o - semi;
        if self.fine.abs() < 1e-9 {
            self.fine = 0.0;
        }
    }
    pub fn offset(&self) -> f64 {
        self.fine + self.semi as f64
    }
    pub fn reset_pitch(&mut self) {
        self.fine = 0.0;
        self.semi = 0;
        self.corr = 0;
    }
    pub fn reset_curve(&mut self) {
        self.drift_in = 0;
        self.drift_out = 0;
        self.vibrato = 100;
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    pub rate: u32,
    pub hop: usize,
    pub frames: Vec<Frame>,
    pub notes: Vec<Note>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Track {
    /// 0 = formants stay, 1 = they move with the pitch
    pub formant_track: f64,
    pub formant_shift: i32,
    /// "keepUnvoiced" | "always"
    pub formants: String,
    /// "psola" | "world": how a corrected voice is made
    pub engine: String,
    pub bpm: f64,
    pub meter: [u32; 2],
    /// sample of bar 1 beat 1
    pub first_beat: i64,
    pub scale_root: Option<u8>,
    pub scale: String,
    pub time_quantize: String,
    pub strength: i32,
    pub snap: String,
}
impl Default for Track {
    fn default() -> Self {
        Track {
            formant_track: 0.0,
            formant_shift: 0,
            formants: "keepUnvoiced".into(),
            engine: "psola".into(),
            bpm: 120.0,
            meter: [4, 4],
            first_beat: 0,
            scale_root: None,
            scale: "major".into(),
            time_quantize: "off".into(),
            strength: 100,
            snap: "smart".into(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Audio {
    pub path: String,
    pub sha256: String,
    pub rate: u32,
    pub frames: usize,
}

/// The numbers of the two kinds while they are looked for (`noise::find`).
pub const SIBILANT: u8 = 1;
pub const BREATH: u8 = 2;

/// A breath or a sibilant. The correction leaves it as it was sung; only its level can change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Noise {
    /// samples of the source
    pub start: i64,
    pub len: i64,
    /// "breath" | "sibilant"
    pub kind: String,
    /// dB
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gain: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub format: String,
    pub version: u32,
    #[serde(default)]
    pub audio: Audio,
    #[serde(default)]
    pub track: Track,
    pub notes: Vec<Note>,
    /// absent in a project made before they were looked for: it stays as it was until `findNoises`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub noises: Option<Vec<Noise>>,
    #[serde(default)]
    pub next_id: u32,
}

impl Project {
    pub fn from_analysis(a: &Analysis, samples: usize) -> Project {
        let mut p = Project {
            format: "poptune-project".into(),
            version: 1,
            audio: Audio { rate: a.rate, frames: samples, ..Default::default() },
            track: Track::default(),
            notes: vec![],
            noises: None,
            next_id: 1,
        };
        for n in &a.notes {
            let mut n = n.clone();
            n.src_start = Some(n.src0());
            n.src_len = Some(n.srcl());
            if n.id.is_empty() {
                n.id = p.new_id();
            }
            p.notes.push(n);
        }
        p
    }
    pub fn new_id(&mut self) -> String {
        let s = format!("n{}", self.next_id);
        self.next_id += 1;
        s
    }
    pub fn check(&self) -> Result<(), String> {
        let rate = self.audio.rate as f64;
        let min = (MIN_NOTE * rate) as i64;
        for (i, n) in self.notes.iter().enumerate() {
            let e = |m: &str| Err(format!("note {}: {m}", n.id));
            if n.len < min.min(n.srcl()) {
                return e("too short");
            }
            if n.start < 0 || n.end() > self.audio.frames as i64 {
                return e("outside the file");
            }
            if i > 0 && self.notes[i - 1].end() > n.start {
                return e("overlaps the previous one");
            }
            if i > 0 && self.notes[i - 1].src1() > n.src0() {
                return e("source overlaps the previous one");
            }
            if n.dev().abs() > 50.0 + 1e-6 {
                return e("deviation over 50 cents");
            }
            let r = n.len as f64 / n.srcl().max(1) as f64;
            if !(0.249..=4.001).contains(&r) {
                return e("stretched beyond the limits");
            }
        }
        Ok(())
    }
}
