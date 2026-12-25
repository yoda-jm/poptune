//! One open project: audio, analysis, notes, undo. What the command line, the editor and later the plugin hold.

use crate::command::{self, Command};
use crate::curve;
use crate::dsp::Reader;
use crate::model::*;
use crate::psola::{prepare, Prepared};
use crate::synth::{self, Gain, Grain, Plan};
use crate::timemap::TimeMap;
use crate::world::World;
use serde::{Deserialize, Serialize};

/// What an edit changed, enough to go back.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Patch {
    /// ids present after the edit and not (or not the same) before
    del: Vec<String>,
    put: Vec<Note>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    track: Option<Track>,
    /// the breaths and sibilants, when they are not the same (the inner None: not looked for yet)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    noises: Option<Noises>,
    #[serde(rename = "nextId")]
    next_id: u32,
}
/// A list of one, so that "not looked for" survives JSON.
type Noises = (Option<Vec<Noise>>,);
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    undo: Vec<Patch>,
    redo: Vec<Patch>,
}
const KEPT: usize = 500;

fn patch(from: &Project, to: &Project) -> Patch {
    // from -> to
    let changed = |a: &Project, b: &Project| -> Vec<Note> {
        b.notes.iter().filter(|n| !a.notes.contains(n)).cloned().collect()
    };
    Patch {
        del: changed(to, from).into_iter().map(|n| n.id).collect(),
        put: changed(from, to),
        track: (from.track != to.track).then(|| to.track.clone()),
        noises: (from.noises != to.noises).then(|| (to.noises.clone(),)),
        next_id: to.next_id,
    }
}
impl Patch {
    fn apply(&self, p: &mut Project) {
        p.notes.retain(|n| !self.del.contains(&n.id));
        p.notes.extend(self.put.iter().cloned());
        p.notes.sort_by_key(|n| n.start);
        if let Some(t) = &self.track {
            p.track = t.clone();
        }
        if let Some(z) = &self.noises {
            p.noises = z.0.clone();
        }
        p.next_id = self.next_id;
    }
}

/// Where the breaths and sibilants sound in the output: they move with what is around them.
fn heard<'a>(p: &'a Project, map: &'a TimeMap) -> impl Iterator<Item = (i64, i64)> + 'a {
    let out = |t: i64| crate::dsp::round_up(map.out(t as f64)) as i64;
    p.noises.iter().flatten().map(move |z| (out(z.start), out(z.start + z.len)))
}

struct Ready {
    map: TimeMap,
    curves: curve::Curves,
    plan: Plan,
    /// what has a gain, in output time: the notes, the breaths and sibilants
    gains: [Vec<Gain>; 2],
}

pub struct Session {
    pub pcm: Vec<f32>,
    pub analysis: Analysis,
    pub project: Project,
    pub history: History,
    /// the project before the gesture in progress
    base: Option<Project>,
    prep: Prepared,
    reader: Reader,
    world: World,
    ready: Option<Ready>,
    /// what the caller of `dirty` has heard of
    heard: Option<(Vec<Grain>, [Vec<Gain>; 2])>,
}

impl Session {
    pub fn new(pcm: Vec<f32>, rate: u32, fmin: Option<f64>, fmax: Option<f64>) -> Session {
        let a = crate::analyse(&pcm, rate, fmin, fmax);
        let p = Project::from_analysis(&a, pcm.len());
        Session::fresh(pcm, a, p)
    }
    /// A new project: its breaths and sibilants are looked for.
    pub fn fresh(pcm: Vec<f32>, analysis: Analysis, project: Project) -> Session {
        let mut s = Session::open(pcm, analysis, project, History::default());
        s.find_noises();
        s
    }
    fn find_noises(&mut self) {
        if self.project.noises.is_none() {
            self.project.noises = Some(crate::noise::find(&self.pcm, &self.analysis, &self.prep.class));
        }
    }
    pub fn open(pcm: Vec<f32>, analysis: Analysis, mut project: Project, history: History) -> Session {
        project.audio.frames = pcm.len();
        project.audio.rate = analysis.rate;
        let prep = prepare(&pcm, &analysis);
        Session { pcm, analysis, project, history, base: None, prep, reader: Reader::default(), world: World::default(), ready: None, heard: None }
    }

    /// Applies a command as one undo step.
    pub fn apply(&mut self, c: &Command) -> Result<bool, String> {
        self.begin();
        let r = self.preview(c);
        if r.is_err() {
            self.cancel();
        }
        r.map(|_| self.commit())
    }
    /// A gesture: `begin`, then `preview` as often as needed (each from the same start), then `commit` or `cancel`.
    pub fn begin(&mut self) {
        if self.base.is_none() {
            self.base = Some(self.project.clone());
        }
    }
    pub fn preview(&mut self, c: &Command) -> Result<(), String> {
        let mut p = self.base.as_ref().unwrap_or(&self.project).clone();
        if *c == Command::FindNoises {
            self.project = p;
            self.find_noises();
        } else {
            command::apply(&mut p, &self.analysis, c)?;
            self.project = p;
        }
        self.ready = None;
        Ok(())
    }
    pub fn commit(&mut self) -> bool {
        let Some(base) = self.base.take() else { return false };
        if base.notes == self.project.notes && base.track == self.project.track && base.noises == self.project.noises {
            self.project = base;
            return false;
        }
        self.history.undo.push(patch(&self.project, &base));
        if self.history.undo.len() > KEPT {
            self.history.undo.remove(0);
        }
        self.history.redo.clear();
        true
    }
    pub fn cancel(&mut self) {
        if let Some(b) = self.base.take() {
            self.project = b;
            self.ready = None;
        }
    }
    fn step(&mut self, back: bool) -> bool {
        self.cancel();
        let h = &mut self.history;
        let (from, to) = if back { (&mut h.undo, &mut h.redo) } else { (&mut h.redo, &mut h.undo) };
        let Some(x) = from.pop() else { return false };
        let before = self.project.clone();
        x.apply(&mut self.project);
        to.push(patch(&self.project, &before));
        self.ready = None;
        true
    }
    pub fn undo(&mut self) -> bool {
        self.step(true)
    }
    pub fn redo(&mut self) -> bool {
        self.step(false)
    }
    pub fn depth(&self) -> (usize, usize) {
        (self.history.undo.len(), self.history.redo.len())
    }

    fn ready(&mut self) -> &Ready {
        let (a, p, prep) = (&self.analysis, &self.project, &self.prep);
        self.ready.get_or_insert_with(|| {
            let map = TimeMap::new(p, prep, a.hop);
            let curves = curve::curves(a, p, &map);
            let plan = synth::plan(prep, &map, &curves, p.track.formants == "always", p.track.engine == "world");
            let notes = p.notes.iter().filter(|n| n.gain != 0.0).map(|n| (n.start, n.end(), n.gain)).collect();
            let noises = heard(p, &map).zip(p.noises.iter().flatten()).filter(|(_, z)| z.gain != 0.0).map(|((a, b), z)| (a, b, z.gain)).collect();
            let gains = [notes, noises];
            Ready { map, curves, plan, gains }
        })
    }
    /// The output range that changed since the last call; the whole file the first time.
    pub fn dirty(&mut self) -> Option<(usize, usize)> {
        self.ready();
        let r = self.ready.as_ref().unwrap();
        let n = self.pcm.len();
        let now = (r.plan.grains.clone(), r.gains.clone());
        let Some(old) = self.heard.replace(now) else { return (n > 0).then_some((0, n)) };
        let (new, gains) = self.heard.as_ref().unwrap();
        let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
        // the plans agree up to some grain and from some grain on; the level of a grain depends on its neighbours
        const NEAR: usize = 6;
        let same = |(x, y): &(&Grain, &Grain)| x == y;
        let head = old.0.iter().zip(new).take_while(same).count();
        if head < new.len() || head < old.0.len() {
            let tail = old.0.iter().rev().zip(new.iter().rev()).take_while(same).count();
            let reach = 0.05 * self.analysis.rate as f64;
            for g in [&old.0, new] {
                a = a.min(g[head.saturating_sub(NEAR)].s - reach);
                b = b.max(g[(g.len() - tail + NEAR).min(g.len() - 1)].s + reach);
            }
        }
        let half = 0.005 * self.analysis.rate as f64;
        for (old, new) in old.1.iter().zip(gains) {
            for (x, y) in [(old, new), (new, old)] {
                for g in x.iter().filter(|g| !y.contains(g)) {
                    a = a.min(g.0 as f64 - half);
                    b = b.max(g.1 as f64 + half);
                }
            }
        }
        let (a, b) = (a.max(0.0) as usize, (b.max(0.0) as usize + 2).min(n));
        (a < b).then_some((a, b))
    }
    /// Output samples [a, b): the same whatever the range they are asked in.
    pub fn render(&mut self, a: usize, b: usize) -> Vec<f32> {
        self.ready();
        let r = self.ready.as_ref().unwrap();
        synth::render(&self.pcm, &self.project, &self.prep, &r.plan, [&r.gains[0], &r.gains[1]], &self.reader, &mut self.world, a, b)
    }
    pub fn render_all(&mut self) -> Vec<f32> {
        self.render(0, self.pcm.len())
    }
    /// The curve to draw, one value per output frame.
    pub fn curve(&mut self) -> Vec<Option<f64>> {
        self.ready();
        let r = self.ready.as_ref().unwrap();
        curve::drawn(&self.analysis, &r.map, &r.curves)
    }
    /// Source time heard at each output frame (to draw the waveform where it now is).
    pub fn source_times(&mut self) -> Vec<f64> {
        let n = self.analysis.frames.len();
        let hop = self.analysis.hop as f64;
        let r = self.ready();
        (0..n).map(|k| r.map.src(k as f64 * hop)).collect()
    }
    /// Start and end in the output of each of `project.noises`.
    pub fn noise_spans(&mut self) -> Vec<(i64, i64)> {
        self.ready();
        heard(&self.project, &self.ready.as_ref().unwrap().map).collect()
    }
    pub fn snap(&self, id: &str, t: f64) -> f64 {
        command::snap(&self.project.track, self.analysis.rate as f64, id, t)
    }
    pub fn midi(&self) -> Vec<u8> {
        crate::midi::file(&self.project)
    }
}
