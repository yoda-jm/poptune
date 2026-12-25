//! What the plugin does apart from the host and the window: it keeps the sound that passes, a worker thread finds and
//! corrects the notes, and the audio thread plays the result at the same place of the timeline.

use arc_swap::ArcSwap;
use poptune_core::command::Command;
use poptune_core::session::History;
use poptune_core::{sound, Analysis, Noise, Note, Project, Session, Track};
use rtrb::{Consumer, Producer, RingBuffer};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Longest stretch of timeline kept, seconds.
pub const LONGEST: f64 = 20.0 * 60.0;
/// samples per value of `Play::peaks`
pub const PEAK: usize = 256;
const PART: usize = 512;

/// What the audio thread plays.
#[derive(Default)]
pub struct Play {
    /// timeline position of the first sample
    pub start: i64,
    pub rate: u32,
    /// the sound as it came in, then corrected
    pub orig: Arc<Vec<f32>>,
    pub out: Vec<f32>,
    pub peaks: Vec<(f32, f32)>,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum State {
    #[default]
    Empty,
    /// waits for the host to play
    Armed,
    /// seconds kept so far
    Capturing(f32),
    Analysing,
    Ready,
    /// the corrections are there, the sound is not on this computer
    Missing,
}
/// What the window shows.
#[derive(Clone, Default)]
pub struct View {
    pub state: State,
    /// goes up with every change of the notes
    pub rev: u64,
    pub start: i64,
    pub rate: u32,
    pub frames: usize,
    pub hop: usize,
    pub track: Track,
    pub notes: Vec<Note>,
    /// None: not looked for yet
    pub noises: Option<Vec<Noise>>,
    /// where each of them sounds
    pub noise_spans: Vec<(i64, i64)>,
    pub curve: Vec<Option<f64>>,
    pub depth: (usize, usize),
    /// the last command refused, with a number to tell two apart
    pub error: (u32, String),
}

/// The host's tempo grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub bpm: f64,
    pub meter: [u32; 2],
    /// timeline position of beat 0
    pub zero: i64,
}
/// The host's transport for one block.
#[derive(Clone, Copy, Default)]
pub struct Host {
    pub playing: bool,
    pub pos: i64,
    pub rate: u32,
    pub grid: Option<Grid>,
}

pub enum Msg {
    Arm,
    Disarm,
    Edit(Command),
    /// a gesture: each preview starts from the notes as they were before it
    Preview(Command),
    End(bool),
    Undo(bool),
    Load,
}

/// Kept in the host's session.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub version: u32,
    pub start: i64,
    pub rate: u32,
    /// of the captured sound; the file has this name
    pub sha: String,
    /// what found the notes; empty in the sessions of the first version
    pub detector: String,
    pub project: Option<Project>,
    pub history: History,
}

pub struct Shared {
    pub armed: AtomicBool,
    /// play the sound as it came in
    pub original: AtomicBool,
    pub playing: AtomicBool,
    /// what comes in is not what was captured there
    pub differs: AtomicBool,
    /// the worker did not follow
    lost: AtomicBool,
    pub pos: AtomicI64,
    pub rate: AtomicU32,
    /// listening while the host is stopped: next position (or none, -1), then loop start and end
    pub hear: AtomicI64,
    pub hear_from: AtomicI64,
    pub hear_to: AtomicI64,
    pub play: ArcSwap<Play>,
    pub view: ArcSwap<View>,
    pub saved: Mutex<Saved>,
    pub to: Mutex<Sender<Msg>>,
    grid: Mutex<Option<Grid>>,
    /// goes up when what the host's session must keep has changed
    pub saves: AtomicU32,
}
impl Shared {
    pub fn send(&self, m: Msg) {
        let _ = self.to.lock().unwrap().send(m);
    }
    /// Kept, then read by the worker.
    pub fn restore(&self, s: Saved) {
        *self.saved.lock().unwrap() = s;
        self.send(Msg::Load);
    }
}

type Head = (i64, usize);

pub fn make(captures: PathBuf) -> (Arc<Shared>, Player, Worker) {
    let (to, from) = channel();
    let (tx, rx) = RingBuffer::new(1 << 21);
    let (htx, hrx) = RingBuffer::new(1 << 15);
    let shared = Arc::new(Shared {
        armed: false.into(),
        original: false.into(),
        playing: false.into(),
        differs: false.into(),
        lost: false.into(),
        pos: 0.into(),
        rate: 0.into(),
        hear: (-1).into(),
        hear_from: 0.into(),
        hear_to: 0.into(),
        play: Default::default(),
        view: Default::default(),
        saved: Default::default(),
        to: Mutex::new(to),
        grid: Mutex::new(None),
        saves: 0.into(),
    });
    let player = Player { shared: shared.clone(), sound: tx, heads: htx, next: i64::MIN, mix: 0.0, gain: 1.0, bad: 0 };
    let worker = Worker {
        shared: shared.clone(),
        from,
        sound: rx,
        heads: hrx,
        captures,
        s: None,
        start: 0,
        sha: String::new(),
        detector: String::new(),
        take: None,
        old: vec![],
        rev: 0,
        error: (0, String::new()),
    };
    (shared, player, worker)
}

// ---- audio thread

pub struct Player {
    shared: Arc<Shared>,
    sound: Producer<f32>,
    heads: Producer<Head>,
    /// position expected if the host goes on
    next: i64,
    /// 0 = what comes in, 1 = the corrected sound
    mix: f32,
    /// level of what comes in against the capture: a fade or a gain set in the host since then is kept
    gain: f32,
    /// samples in a row that are not the capture
    bad: usize,
}

impl Player {
    pub fn process(&mut self, ch: &mut [&mut [f32]], host: Host) {
        let n = ch.first().map_or(0, |c| c.len());
        let s = self.shared.clone();
        s.playing.store(host.playing, Relaxed);
        s.pos.store(host.pos, Relaxed);
        s.rate.store(host.rate, Relaxed);
        if let Some(mut g) = host.grid.and_then(|_| s.grid.try_lock().ok()) {
            *g = host.grid;
        }
        let play = s.play.load();
        if !host.playing {
            self.next = i64::MIN;
            self.hear(ch, n, &s, &play, host.rate);
            return;
        }
        s.hear.store(-1, Relaxed);
        if host.pos != self.next {
            self.bad = 0;
            self.gain = 1.0;
        }
        let jump = host.pos != self.next;
        self.next = host.pos + n as i64;
        let armed = s.armed.load(Relaxed);
        let mut a = 0;
        while a < n {
            let b = (a + PART).min(n);
            self.part(ch, a, b, host.pos + a as i64, host.rate, &s, &play, armed, jump && a == 0);
            a = b;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn part(&mut self, ch: &mut [&mut [f32]], a: usize, b: usize, pos: i64, rate: u32, s: &Shared, play: &Play, armed: bool, jump: bool) {
        let n = b - a;
        let mut x = [0f32; PART];
        let k = 1.0 / ch.len() as f32;
        for c in ch.iter() {
            for (x, v) in x.iter_mut().zip(&c[a..b]) {
                *x += v * k;
            }
        }
        let x = &x[..n];
        if armed {
            if self.sound.slots() < n || self.heads.slots() < 1 {
                s.lost.store(true, Relaxed);
            } else {
                let mut w = self.sound.write_chunk(n).unwrap();
                let (p, q) = w.as_mut_slices();
                let m = p.len();
                p.copy_from_slice(&x[..m]);
                q.copy_from_slice(&x[m..]);
                w.commit_all();
                let _ = self.heads.push((pos, n));
            }
        }
        let len = play.out.len() as i64;
        let at = pos - play.start;
        let usable = !armed && play.rate == rate && at + n as i64 > 0 && at < len;
        if !usable {
            self.mix = 0.0;
            if !armed {
                s.differs.store(false, Relaxed);
            }
            return;
        }
        let get = |v: &[f32], i: i64| if i >= 0 && i < len { v[i as usize] } else { 0.0 };
        // is it still the captured sound, up to its level?
        let (mut oo, mut xx, mut xo) = (0f64, 0f64, 0f64);
        for (i, &x) in x.iter().enumerate() {
            let i = at + i as i64;
            if i < 0 || i >= len {
                continue;
            }
            let (o, x) = (play.orig[i as usize] as f64, x as f64);
            oo += o * o;
            xx += x * x;
            xo += x * o;
        }
        let quiet = 1e-9 * n as f64;
        let mut gain = self.gain;
        let enough = (rate as usize) / 20;
        if xx <= quiet && oo <= quiet {
        } else if oo <= quiet {
            self.bad = enough;
        } else if xx <= quiet {
            (self.bad, gain) = (0, 0.0);
        } else if xx - xo * xo / oo > 0.02 * xx {
            self.bad += n;
        } else {
            self.bad = 0;
            gain = ((xo / oo) as f32).clamp(-8.0, 8.0);
            if (gain - 1.0).abs() < 1e-4 {
                gain = 1.0;
            }
        }
        if jump {
            self.gain = gain;
        }
        let differs = self.bad >= enough;
        s.differs.store(differs, Relaxed);
        let wanted = !differs && !s.original.load(Relaxed);
        let ramp = 0.005 * rate as f32;
        let goal = |i: i64| if wanted && i >= 0 && i < len { ((len - i) as f32 / ramp).min(1.0) } else { 0.0 };
        if jump {
            self.mix = goal(at);
        }
        let (g0, dg) = (self.gain, (gain - self.gain) / n as f32);
        self.gain = gain;
        for i in 0..n {
            let j = at + i as i64;
            let t = goal(j);
            self.mix += (t - self.mix).clamp(-1.0 / ramp, 1.0 / ramp);
            if self.mix <= 0.0 {
                continue;
            }
            let y = get(&play.out, j) * if dg == 0.0 { gain } else { g0 + dg * (i + 1) as f32 };
            for c in ch.iter_mut() {
                let v = &mut c[a + i];
                *v = if self.mix >= 1.0 { y } else { *v + self.mix * (y - *v) };
            }
        }
    }

    /// The host is stopped: the plugin plays a passage by itself.
    fn hear(&mut self, ch: &mut [&mut [f32]], n: usize, s: &Shared, play: &Play, rate: u32) {
        let mut p = s.hear.load(Relaxed);
        if p < 0 || play.rate != rate {
            return;
        }
        let began = p;
        let (from, to) = (s.hear_from.load(Relaxed), s.hear_to.load(Relaxed).min(play.out.len() as i64));
        let from_orig = s.original.load(Relaxed);
        let ramp = 0.005 * rate as f32;
        for i in 0..n {
            if p >= to {
                p = from;
            }
            if p < 0 || p >= to {
                p = -1;
                break;
            }
            let v = if from_orig { play.orig[p as usize] } else { play.out[p as usize] };
            let fade = (((p - from).min(to - 1 - p)) as f32 / ramp).clamp(0.0, 1.0);
            for c in ch.iter_mut() {
                c[i] += v * fade;
            }
            p += 1;
        }
        // unless the window has asked for something else meanwhile
        let _ = s.hear.compare_exchange(began, p, Relaxed, Relaxed);
    }
}

// ---- worker thread

/// The sound being captured, from `start` on.
struct Take {
    start: i64,
    pcm: Vec<f32>,
    last: Instant,
}

pub struct Worker {
    shared: Arc<Shared>,
    from: Receiver<Msg>,
    sound: Consumer<f32>,
    heads: Consumer<Head>,
    captures: PathBuf,
    s: Option<Session>,
    start: i64,
    sha: String,
    detector: String,
    take: Option<Take>,
    /// sounds the audio thread may still be reading: freed here, never there
    old: Vec<Arc<Play>>,
    rev: u64,
    error: (u32, String),
}

pub fn captures() -> PathBuf {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_default();
    std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).unwrap_or(home.join(".local/share")).join("poptune/captures")
}

impl Worker {
    pub fn spawn(mut self, stop: Arc<AtomicBool>) -> JoinHandle<()> {
        std::thread::Builder::new()
            .name("poptune".into())
            .spawn(move || while !stop.load(Relaxed) && self.turn(Duration::from_millis(15)) {})
            .expect("a thread")
    }

    /// Waits for work and does it.
    pub fn turn(&mut self, wait: Duration) -> bool {
        let first = match self.from.recv_timeout(wait) {
            Ok(m) => Some(m),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return false,
        };
        let mut list: Vec<Msg> = first.into_iter().chain(self.from.try_iter()).collect();
        // of a run of previews only the last one counts
        let mut k = 0;
        while k + 1 < list.len() {
            if matches!((&list[k], &list[k + 1]), (Msg::Preview(_), Msg::Preview(_))) {
                list.remove(k);
            } else {
                k += 1;
            }
        }
        let some = !list.is_empty();
        let mut kept = false;
        for m in list {
            kept |= !matches!(m, Msg::Preview(_));
            self.message(m);
        }
        if some && self.s.is_some() && !self.shared.armed.load(Relaxed) {
            self.show(State::Ready);
            self.render();
            if kept {
                self.save();
            }
        }
        self.capture();
        self.old.retain(|p| Arc::strong_count(p) > 1);
        true
    }

    fn message(&mut self, m: Msg) {
        match m {
            Msg::Arm => {
                self.drain();
                self.take = None;
                self.shared.lost.store(false, Relaxed);
                self.shared.armed.store(true, Relaxed);
                return self.show(State::Armed);
            }
            Msg::Disarm => return self.finish(),
            Msg::Load => return self.load(),
            _ => {}
        }
        let Some(s) = &mut self.s else { return };
        let r = match m {
            Msg::Edit(c) => s.apply(&c).map(|_| ()),
            Msg::Preview(c) => {
                s.begin();
                s.preview(&c)
            }
            Msg::End(true) => {
                s.commit();
                Ok(())
            }
            Msg::End(false) => {
                s.cancel();
                Ok(())
            }
            Msg::Undo(back) => {
                if back {
                    s.undo();
                } else {
                    s.redo();
                }
                Ok(())
            }
            _ => Ok(()),
        };
        if let Err(e) = r {
            self.error = (self.error.0 + 1, e);
        }
    }

    fn show(&mut self, state: State) {
        self.rev += 1;
        let mut v = View { state, rev: self.rev, error: self.error.clone(), start: self.start, ..Default::default() };
        if let Some(s) = &mut self.s {
            v.rate = s.analysis.rate;
            v.hop = s.analysis.hop;
            v.frames = s.pcm.len();
            v.curve = s.curve();
            v.track = s.project.track.clone();
            v.notes = s.project.notes.clone();
            v.noises = s.project.noises.clone();
            v.noise_spans = s.noise_spans();
            v.depth = s.depth();
        }
        self.shared.view.store(Arc::new(v));
    }

    /// Makes what changed heard.
    fn render(&mut self) {
        let Some(s) = &mut self.s else { return };
        let now = self.shared.play.load_full();
        let same = now.start == self.start && now.out.len() == s.pcm.len() && now.rate == s.analysis.rate && *now.orig == s.pcm;
        let dirty = s.dirty();
        let Some((a, b)) = (if same { dirty } else { Some((0, s.pcm.len())) }) else { return };
        let mut out = if same { now.out.clone() } else { vec![0.0; s.pcm.len()] };
        out[a..b].copy_from_slice(&s.render(a, b));
        let mut peaks = if same { now.peaks.clone() } else { vec![(0.0, 0.0); out.len().div_ceil(PEAK)] };
        for (k, p) in peaks.iter_mut().enumerate().take(b.div_ceil(PEAK)).skip(a / PEAK) {
            let v = &out[k * PEAK..((k + 1) * PEAK).min(out.len())];
            *p = v.iter().fold((0.0, 0.0), |m, &x| (x.min(m.0), x.max(m.1)));
        }
        let orig = if same { now.orig.clone() } else { Arc::new(s.pcm.clone()) };
        let rate = s.analysis.rate;
        self.play(Play { start: self.start, rate, orig, out, peaks });
    }
    fn play(&mut self, p: Play) {
        self.old.push(self.shared.play.swap(Arc::new(p)));
    }

    fn save(&mut self) {
        let Some(s) = &self.s else { return };
        *self.shared.saved.lock().unwrap() = Saved {
            version: 1,
            start: self.start,
            rate: s.analysis.rate,
            sha: self.sha.clone(),
            detector: self.detector.clone(),
            project: Some(s.project.clone()),
            history: s.history.clone(),
        };
        self.shared.saves.fetch_add(1, Relaxed);
    }

    // ---- capture

    fn drain(&mut self) {
        while self.heads.pop().is_ok() {}
        let n = self.sound.slots();
        if let Ok(c) = self.sound.read_chunk(n) {
            c.commit_all();
        }
    }
    fn capture(&mut self) {
        if !self.shared.armed.load(Relaxed) {
            return;
        }
        // read before the sound: once stopped, nothing more comes
        let playing = self.shared.playing.load(Relaxed);
        let rate = self.shared.rate.load(Relaxed).max(1);
        let mut came = false;
        while let Ok((pos, n)) = self.heads.pop() {
            let Ok(c) = self.sound.read_chunk(n) else { break };
            let t = self.take.get_or_insert_with(|| Take { start: pos, pcm: vec![], last: Instant::now() });
            let end = (pos + n as i64).max(t.start + t.pcm.len() as i64);
            if (end - pos.min(t.start)) as f64 > LONGEST * rate as f64 {
                c.commit_all();
                continue;
            }
            if pos < t.start {
                t.pcm.splice(0..0, std::iter::repeat_n(0.0, (t.start - pos) as usize));
                t.start = pos;
            }
            t.pcm.resize((end - t.start) as usize, 0.0);
            let at = (pos - t.start) as usize;
            let (p, q) = c.as_slices();
            t.pcm[at..at + p.len()].copy_from_slice(p);
            t.pcm[at + p.len()..at + n].copy_from_slice(q);
            c.commit_all();
            t.last = Instant::now();
            came = true;
        }
        let Some(t) = &self.take else { return };
        if !came && (!playing || t.last.elapsed() > Duration::from_secs(2)) {
            return self.finish();
        }
        if came {
            let secs = t.pcm.len() as f32 / rate as f32;
            let old = self.shared.view.load_full();
            self.rev += 1;
            self.shared.view.store(Arc::new(View { state: State::Capturing(secs), rev: self.rev, ..(*old).clone() }));
        }
    }

    /// The capture is over: finds its notes, or takes back those of the same sound.
    fn finish(&mut self) {
        self.shared.armed.store(false, Relaxed);
        let Some(t) = self.take.take() else { return self.idle() };
        let take = Some(trim(t.start, t.pcm, self.shared.rate.load(Relaxed)));
        self.drain();
        if self.shared.lost.swap(false, Relaxed) {
            self.error = (self.error.0 + 1, "capture incomplete".into());
            return self.idle();
        }
        let Some((start, pcm)) = take.filter(|t| !t.1.is_empty()) else {
            self.error = (self.error.0 + 1, "nothing heard".into());
            return self.idle();
        };
        self.show(State::Analysing);
        let rate = self.shared.rate.load(Relaxed);
        let grid = *self.shared.grid.lock().unwrap();
        // the same sound as before, here or elsewhere: its corrections stay
        let saved = self.shared.saved.lock().unwrap().clone();
        let sha = hash(&pcm, rate);
        if saved.sha == sha && saved.project.is_some() {
            self.detector = saved.detector;
            self.open(start, pcm, rate, sha, saved.project, saved.history);
        } else {
            let had = self.s.take().filter(|s| s.analysis.rate == rate).map(|s| (self.start, s));
            match had {
                Some((s0, s)) if (start.max(s0) - (start + pcm.len() as i64).min(s0 + s.pcm.len() as i64)) as f64 <= LONGEST * rate as f64 => {
                    let (start, pcm, changed) = union(s0, &s.pcm, start, &pcm);
                    let sha = hash(&pcm, rate);
                    if changed.is_empty() {
                        self.open(start, pcm, rate, sha, Some(s.project), s.history);
                    } else {
                        self.open(start, pcm, rate, sha, None, History::default());
                        carry(self.s.as_mut().unwrap(), &s.project, s0 - start, &changed);
                    }
                }
                _ => self.open(start, pcm, rate, sha, None, History::default()),
            }
        }
        let (start, s) = (self.start, self.s.as_mut().unwrap());
        if let Some(g) = grid {
            let t = &mut s.project.track;
            (t.bpm, t.meter, t.first_beat) = (g.bpm, g.meter, g.zero - start);
        }
        self.show(State::Ready);
        self.render();
        self.save();
        self.shared.differs.store(false, Relaxed);
    }
    fn idle(&mut self) {
        let missing = self.shared.saved.lock().unwrap().project.is_some();
        self.show(if self.s.is_some() { State::Ready } else if missing { State::Missing } else { State::Empty });
    }

    fn open(&mut self, start: i64, pcm: Vec<f32>, rate: u32, sha: String, project: Option<Project>, history: History) {
        let wav = self.captures.join(format!("{sha}.wav"));
        if project.is_none() {
            self.detector = poptune_core::detect::DETECTOR.into();
        }
        let json = self.captures.join(match self.detector.as_str() {
            "" => format!("{sha}.json"),
            d => format!("{sha}-{d}.json"),
        });
        let known: Option<Analysis> = std::fs::read(&json).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let a = known.unwrap_or_else(|| {
            let a = poptune_core::analyse(&pcm, rate, None, None);
            let _ = std::fs::create_dir_all(&self.captures);
            let _ = serde_json::to_vec(&a).map(|b| std::fs::write(&json, b));
            a
        });
        if !wav.exists() {
            let _ = std::fs::write(&wav, sound::wav(&pcm, rate, false));
        }
        self.s = Some(match project {
            Some(p) => Session::open(pcm, a, p, history),
            None => {
                let p = Project::from_analysis(&a, pcm.len());
                Session::fresh(pcm, a, p)
            }
        });
        self.start = start;
        self.sha = sha;
    }

    fn load(&mut self) {
        let saved = self.shared.saved.lock().unwrap().clone();
        if self.s.is_some() && saved.sha == self.sha && !self.sha.is_empty() {
            // the host takes back an earlier state of the same capture
        } else {
            self.s = None;
        }
        let Some(project) = saved.project else {
            self.play(Play::default());
            return self.show(State::Empty);
        };
        if self.s.is_none() {
            self.show(State::Analysing);
        }
        let pcm = match self.s.take() {
            Some(s) => Some(s.pcm),
            None => std::fs::read(self.captures.join(format!("{}.wav", saved.sha)))
                .ok()
                .and_then(|b| sound::read(&b).ok())
                .map(|s| s.pcm)
                .filter(|p| hash(p, saved.rate) == saved.sha),
        };
        let Some(pcm) = pcm else {
            self.play(Play::default());
            return self.show(State::Missing);
        };
        self.detector = saved.detector;
        self.open(saved.start, pcm, saved.rate, saved.sha, Some(project), saved.history);
    }
}

fn hash(pcm: &[f32], rate: u32) -> String {
    let mut h = Sha256::new();
    h.update(rate.to_le_bytes());
    for c in pcm.chunks(4096) {
        let b: Vec<u8> = c.iter().flat_map(|x| x.to_le_bytes()).collect();
        h.update(&b);
    }
    h.finalize()[..16].iter().map(|b| format!("{b:02x}")).collect()
}

/// Without the silence at both ends. An end that falls in the middle of a sound carries the host's own fade: 50 ms go.
fn trim(start: i64, mut pcm: Vec<f32>, rate: u32) -> (i64, Vec<f32>) {
    let loud = |x: &f32| x.abs() > 1e-7;
    let edge = rate as usize / 20;
    let (Some(a), Some(b)) = (pcm.iter().position(loud), pcm.iter().rposition(loud)) else { return (start, vec![]) };
    let a = if a < 64 { edge.min(b) } else { a };
    let b = if b + 64 >= pcm.len() { b.saturating_sub(edge) } else { b + 1 };
    if a >= b {
        return (start, vec![]);
    }
    pcm.truncate(b);
    pcm.drain(..a);
    (start + a as i64, pcm)
}

/// The old capture with the new one over it, and the stretches where the sound is not the old one's.
fn union(s0: i64, old: &[f32], s1: i64, new: &[f32]) -> (i64, Vec<f32>, Vec<(i64, i64)>) {
    let start = s0.min(s1);
    let end = (s0 + old.len() as i64).max(s1 + new.len() as i64);
    let mut v = vec![0.0; (end - start) as usize];
    let (a, b) = ((s0 - start) as usize, (s1 - start) as usize);
    v[a..a + old.len()].copy_from_slice(old);
    v[b..b + new.len()].copy_from_slice(new);
    let mut changed: Vec<(i64, i64)> = vec![];
    for k in (0..v.len()).step_by(PART) {
        let e = (k + PART).min(v.len());
        if (k..e).any(|i| (if i >= a && i < a + old.len() { old[i - a] } else { 0.0 }) != v[i]) {
            match changed.last_mut() {
                Some(l) if l.1 == k as i64 => l.1 = e as i64,
                _ => changed.push((k as i64, e as i64)),
            }
        }
    }
    (start, v, changed)
}

/// Where the sound is the same, the notes stay as they were corrected.
fn carry(s: &mut Session, old: &Project, by: i64, changed: &[(i64, i64)]) {
    let hit = |a: i64, b: i64| changed.iter().any(|c| c.0 < b && a < c.1);
    let mut kept: Vec<Note> = old
        .notes
        .iter()
        .map(|n| {
            let mut n = n.clone();
            n.src_start = Some(n.src0() + by);
            n.src_len = Some(n.srcl());
            n.start += by;
            n
        })
        .filter(|n| !hit(n.src0(), n.src1()))
        .collect();
    let p = &mut s.project;
    p.next_id = p.next_id.max(old.next_id);
    let found = std::mem::take(&mut p.notes);
    let first = kept.len();
    for mut n in found {
        let free = kept[..first].iter().all(|k| (k.end() <= n.start && k.src1() <= n.src0()) || (k.start >= n.end() && k.src0() >= n.src1()));
        if free && hit(n.src0(), n.src1()) {
            n.id = p.new_id();
            kept.push(n);
        }
    }
    kept.sort_by_key(|n| n.start);
    p.notes = kept;
    for z in p.noises.iter_mut().flatten() {
        // the edges may have moved a little: the background of the longer take is not the same
        let near = |o: &&Noise| o.kind == z.kind && o.start + by < z.start + z.len && z.start < o.start + by + o.len;
        z.gain = old.noises.iter().flatten().find(near).map_or(0.0, |o| o.gain);
    }
    p.track = old.track.clone();
}
