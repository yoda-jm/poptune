//! The core for the browser: one open sound per module instance, called through memory.
//!
//! `alloc` a buffer, write a request (or a sound file) in it, call; the answer is at `out()`.
//! Every call returns the length of the answer, negative when it is an error message.

use poptune_core::command::Command;
use poptune_core::session::{History, Session};
use poptune_core::{propose, sound, Analysis, Project};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;

#[derive(Default)]
struct State {
    s: Option<Session>,
    out: Vec<u8>,
    pcm: Vec<f32>,
}
thread_local!(static STATE: RefCell<State> = RefCell::default());

#[no_mangle]
pub extern "C" fn alloc(n: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; n].into_boxed_slice()) as *mut u8
}
/// # Safety
/// `p` comes from `alloc(n)` and is not used again.
#[no_mangle]
pub unsafe extern "C" fn release(p: *mut u8, n: usize) {
    drop(Box::from_raw(core::ptr::slice_from_raw_parts_mut(p, n)));
}
#[no_mangle]
pub extern "C" fn out() -> *const u8 {
    STATE.with_borrow(|s| s.out.as_ptr())
}

#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "camelCase")]
enum Request {
    Analyse {
        #[serde(default)]
        fmin: Option<f64>,
        #[serde(default)]
        fmax: Option<f64>,
    },
    Open { analysis: Analysis, project: Project, #[serde(default)] history: History },
    Apply { c: Command },
    Begin,
    Preview { c: Command },
    Commit,
    Cancel,
    Undo,
    Redo,
    Get,
    /// what a project folder holds; without `all`, not the analysis
    Files { #[serde(default)] all: bool },
    Propose { score: Vec<(f64, f64)> },
    Snap { id: String, t: f64 },
}
#[derive(Serialize)]
struct View<'a> {
    project: &'a Project,
    curve: Vec<Option<f64>>,
    src: Option<Vec<f64>>,
    /// where each of `project.noises` sounds
    noises: Vec<(i64, i64)>,
    undo: usize,
    redo: usize,
    dirty: Option<(usize, usize)>,
}

fn view(s: &mut Session, dirty: bool) -> Result<Vec<u8>, String> {
    let curve = s.curve().into_iter().map(|v| v.map(|v| (v * 1000.0).round() / 1000.0)).collect();
    let moved = s.project.notes.iter().any(|n| n.start != n.src0() || n.len != n.srcl());
    let src = moved.then(|| s.source_times());
    let noises = s.noise_spans();
    let dirty = if dirty { s.dirty() } else { None };
    let (undo, redo) = s.depth();
    json(&View { project: &s.project, curve, src, noises, undo, redo, dirty })
}
fn json<T: Serialize>(v: &T) -> Result<Vec<u8>, String> {
    serde_json::to_vec(v).map_err(|e| e.to_string())
}

fn handle(st: &mut State, b: &[u8]) -> Result<Vec<u8>, String> {
    let r: Request = serde_json::from_slice(b).map_err(|e| e.to_string())?;
    match r {
        Request::Analyse { fmin, fmax } => {
            let old = st.s.take().ok_or("no sound")?;
            st.s = Some(Session::new(old.pcm, old.analysis.rate, fmin, fmax));
        }
        Request::Open { analysis, project, history } => {
            let old = st.s.take().ok_or("no sound")?;
            st.s = Some(Session::open(old.pcm, analysis, project, history));
        }
        _ => {}
    }
    let s = st.s.as_mut().ok_or("no sound")?;
    match serde_json::from_slice(b).map_err(|e| e.to_string())? {
        Request::Analyse { .. } | Request::Open { .. } | Request::Get => view(s, true),
        Request::Apply { c } => {
            s.apply(&c)?;
            view(s, true)
        }
        Request::Begin => {
            s.begin();
            Ok(b"null".to_vec())
        }
        Request::Preview { c } => {
            s.preview(&c)?;
            view(s, false)
        }
        Request::Commit => {
            s.commit();
            view(s, true)
        }
        Request::Cancel => {
            s.cancel();
            view(s, true)
        }
        Request::Undo => {
            s.undo();
            view(s, true)
        }
        Request::Redo => {
            s.redo();
            view(s, true)
        }
        Request::Files { all } => json(&serde_json::json!({
            "project": s.project, "analysis": all.then_some(&s.analysis), "history": s.history
        })),
        Request::Propose { score } => {
            let mut a = s.analysis.clone();
            propose::score_v1(&mut a.notes, &score, a.rate as f64);
            json(&a)
        }
        Request::Snap { id, t } => json(&s.snap(&id, t)),
    }
}

fn answer(f: impl FnOnce(&mut State) -> Result<Vec<u8>, String>) -> i32 {
    STATE.with_borrow_mut(|st| match f(st) {
        Ok(v) => {
            st.out = v;
            st.out.len() as i32
        }
        Err(e) => {
            st.out = e.into_bytes();
            -(st.out.len() as i32).max(1)
        }
    })
}

/// # Safety
/// `p` points at `n` bytes.
#[no_mangle]
pub unsafe extern "C" fn call(p: *const u8, n: usize) -> i32 {
    let b = core::slice::from_raw_parts(p, n);
    answer(|st| handle(st, b))
}
/// Reads a WAV or AIFF file; answers {rate, channels, frames}. `analyse` or `open` comes next.
/// # Safety
/// `p` points at `n` bytes.
#[no_mangle]
pub unsafe extern "C" fn load(p: *const u8, n: usize) -> i32 {
    let b = core::slice::from_raw_parts(p, n);
    answer(|st| {
        let snd = sound::read(b)?;
        let info = serde_json::json!({ "rate": snd.rate, "channels": snd.channels, "frames": snd.pcm.len() });
        let hop = (snd.rate as usize + 50) / 100;
        let a = Analysis { rate: snd.rate, hop, frames: vec![], notes: vec![] };
        let p = Project::from_analysis(&a, snd.pcm.len());
        st.s = Some(Session::open(snd.pcm, a, p, History::default()));
        json(&info)
    })
}
/// A mono float WAV from raw samples (sounds the browser decoded itself).
/// # Safety
/// `p` points at `n` floats.
#[no_mangle]
pub unsafe extern "C" fn wav(p: *const f32, n: usize, rate: u32) -> i32 {
    let x = core::slice::from_raw_parts(p, n);
    answer(|_| Ok(sound::wav(x, rate, false)))
}
/// Output samples [a, b) as floats; the source itself with `source`.
#[no_mangle]
pub extern "C" fn render(a: usize, b: usize, source: bool) -> *const f32 {
    STATE.with_borrow_mut(|st| {
        if let Some(s) = st.s.as_mut() {
            st.pcm = if source { s.pcm[a..b].to_vec() } else { s.render(a, b) };
        }
        st.pcm.as_ptr()
    })
}
/// The whole result as a WAV file; `bits` 24 or 32.
#[no_mangle]
pub extern "C" fn export(bits: u32) -> i32 {
    answer(|st| {
        let s = st.s.as_mut().ok_or("no sound")?;
        let y = s.render_all();
        Ok(sound::wav(&y, s.analysis.rate, bits == 24))
    })
}
#[no_mangle]
pub extern "C" fn midi() -> i32 {
    answer(|st| Ok(st.s.as_ref().ok_or("no sound")?.midi()))
}
