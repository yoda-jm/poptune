//! The command line (docs/spec.md 2.3). It reads and writes files; everything else is in the core.



use poptune_core::command::Command;
use poptune_core::model::*;
use poptune_core::session::{History, Session};
use poptune_core::sound;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const HELP: &str = "poptune, note-based pitch editor

  poptune analyse in.wav -o a.json [--fmin Hz] [--fmax Hz] [--score score.json]
  poptune propose a.json --score score.json -o a2.json
  poptune render  in.wav project-or-analysis.json -o out.wav [--from s] [--to s] [--24] [--engine psola|world]
  poptune render  song.poptune -o out.wav [--from s] [--to s] [--24] [--engine psola|world]
  poptune curve   in.wav project-or-analysis.json | song.poptune -o curve.json   (new pitch per 10 ms, null = not sung)
  poptune midi    project.json -o out.mid
  poptune new     in.wav -o song.poptune [--fmin Hz] [--fmax Hz]
  poptune apply   song.poptune '<command JSON>' ['<command JSON>' ...] | undo | redo

score.json: [[sample, MIDI], ...] note starts, each lasting until the next.";

type R<T> = Result<T, String>;

struct Args {
    pos: Vec<String>,
    opt: Vec<(String, String)>,
}
impl Args {
    fn parse() -> R<Args> {
        let mut a = Args { pos: vec![], opt: vec![] };
        let mut it = std::env::args().skip(1);
        while let Some(s) = it.next() {
            match s.as_str() {
                "--24" | "--float" | "--help" | "-h" => a.opt.push((s, String::new())),
                _ if s.starts_with('-') && s.len() > 1 => {
                    let v = it.next().ok_or(format!("{s} needs a value"))?;
                    a.opt.push((s, v));
                }
                _ => a.pos.push(s),
            }
        }
        Ok(a)
    }
    fn get(&self, k: &str) -> Option<&str> {
        self.opt.iter().find(|o| o.0 == k).map(|o| o.1.as_str())
    }
    fn num(&self, k: &str) -> R<Option<f64>> {
        self.get(k).map(|v| v.parse().map_err(|_| format!("{k}: not a number"))).transpose()
    }
    fn out(&self) -> R<PathBuf> {
        self.get("-o").map(PathBuf::from).ok_or("say where to write with -o".into())
    }
    fn at(&self, i: usize) -> R<&str> {
        self.pos.get(i).map(|s| s.as_str()).ok_or(HELP.into())
    }
}

fn load(p: &Path) -> R<Vec<u8>> {
    std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))
}
fn save(p: &Path, b: &[u8]) -> R<()> {
    let tmp = p.with_extension("part");
    std::fs::write(&tmp, b).and_then(|_| std::fs::rename(&tmp, p)).map_err(|e| format!("{}: {e}", p.display()))
}
fn json<T: serde::de::DeserializeOwned>(p: &Path) -> R<T> {
    serde_json::from_slice(&load(p)?).map_err(|e| format!("{}: {e}", p.display()))
}
fn to_json<T: serde::Serialize>(v: &T) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}
fn score(a: &Args) -> R<Option<Vec<(f64, f64)>>> {
    a.get("--score").map(|p| json(Path::new(p))).transpose()
}
fn hash(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|b| format!("{b:02x}")).collect()
}

fn open(dir: &Path) -> R<(Session, sound::Sound)> {
    let project: Project = json(&dir.join("project.json"))?;
    let analysis: Analysis = json(&dir.join("analysis.json"))?;
    let h = dir.join("history.json");
    let history: History = if h.exists() { json(&h)? } else { History::default() };
    let bytes = load(&dir.join(&project.audio.path))?;
    if hash(&bytes) != project.audio.sha256 {
        return Err("the sound file is not the one that was analysed".into());
    }
    let mut s = sound::read(&bytes)?;
    let pcm = std::mem::take(&mut s.pcm);
    Ok((Session::open(pcm, analysis, project, history), s))
}
fn store(dir: &Path, s: &Session) -> R<()> {
    save(&dir.join("history.json"), &to_json(&s.history))?;
    save(&dir.join("project.json"), &to_json(&s.project))
}

/// The project named on the command line: a .poptune folder, or a sound and its project or analysis.
fn sung(a: &Args) -> R<(Session, sound::Sound)> {
    let first = Path::new(a.at(1)?);
    if first.is_dir() {
        open(first)
    } else {
        let mut snd = sound::read(&load(first)?)?;
        let pcm = std::mem::take(&mut snd.pcm);
        let v: Value = json(Path::new(a.at(2)?))?;
        let bad = |e: serde_json::Error| e.to_string();
        let (an, pr) = if v.get("frames").is_some() {
            let an: Analysis = serde_json::from_value(v).map_err(bad)?;
            let pr = Project::from_analysis(&an, pcm.len());
            return Ok((Session::fresh(pcm, an, pr), snd));
        } else {
            let pr: Project = serde_json::from_value(v).map_err(bad)?;
            let an = poptune_core::analyse(&pcm, snd.rate, a.num("--fmin")?, a.num("--fmax")?);
            (an, pr)
        };
        Ok((Session::open(pcm, an, pr, History::default()), snd))
    }
}

fn run() -> R<()> {
    let a = Args::parse()?;
    if a.pos.is_empty() || a.get("--help").is_some() || a.get("-h").is_some() {
        println!("{HELP}");
        return Ok(());
    }
    match a.at(0)? {
        "analyse" => {
            let out = a.out()?;
            let s = sound::read(&load(Path::new(a.at(1)?))?)?;
            let sc = score(&a)?;
            let mut r = poptune_core::analyse(&s.pcm, s.rate, a.num("--fmin")?, a.num("--fmax")?);
            if let Some(sc) = sc {
                poptune_core::propose::score_v1(&mut r.notes, &sc, r.rate as f64);
            }
            save(&out, &to_json(&r))
        }
        "propose" => {
            let mut r: Analysis = json(Path::new(a.at(1)?))?;
            let sc = score(&a)?.ok_or("--score is needed")?;
            poptune_core::propose::score_v1(&mut r.notes, &sc, r.rate as f64);
            save(&a.out()?, &to_json(&r))
        }
        "render" => {
            let (mut s, info) = sung(&a)?;
            if info.channels != 1 {
                return Err("only mono files are rendered".into());
            }
            if let Some(e) = a.get("--engine") {
                if !["psola", "world"].contains(&e) {
                    return Err(format!("--engine: psola or world, not {e}"));
                }
                s.project.track.engine = e.into();
            }
            let rate = s.analysis.rate;
            let at = |v: Option<f64>, d: usize| v.map_or(d, |t| (t * rate as f64).max(0.0) as usize);
            let y = s.render(at(a.num("--from")?, 0), at(a.num("--to")?, s.pcm.len()));
            let peak = y.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            if peak > 1.0 {
                eprintln!("the result peaks at {:+.1} dBFS", 20.0 * peak.log10());
            }
            save(&a.out()?, &sound::wav(&y, rate, a.get("--24").is_some()))
        }
        "curve" => save(&a.out()?, &to_json(&sung(&a)?.0.curve())),
        "midi" => {
            let p = Path::new(a.at(1)?);
            let p: Project = json(&if p.is_dir() { p.join("project.json") } else { p.into() })?;
            save(&a.out()?, &poptune_core::midi::file(&p))
        }
        "new" => {
            let dir = a.out()?;
            if dir.join("project.json").exists() {
                return Err(format!("{} already holds a project", dir.display()));
            }
            let src = std::fs::canonicalize(a.at(1)?).map_err(|e| e.to_string())?;
            let bytes = load(&src)?;
            let snd = sound::read(&bytes)?;
            let mut s = Session::new(snd.pcm, snd.rate, a.num("--fmin")?, a.num("--fmax")?);
            s.project.audio.sha256 = hash(&bytes);
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            // a sound that is already in the folder is named from there: the folder can move, and the editor opens it
            let own = std::fs::canonicalize(&dir).ok().and_then(|d| src.strip_prefix(d).ok().map(Path::to_path_buf));
            s.project.audio.path = own.as_ref().unwrap_or(&src).to_string_lossy().into();
            save(&dir.join("analysis.json"), &to_json(&s.analysis))?;
            store(&dir, &s)
        }
        "apply" => {
            let dir = Path::new(a.at(1)?);
            a.at(2)?;
            let (mut s, _) = open(dir)?;
            for c in &a.pos[2..] {
                match c.as_str() {
                    "undo" => s.undo(),
                    "redo" => s.redo(),
                    _ => {
                        let c: Command = serde_json::from_str(c).map_err(|e| format!("command: {e}"))?;
                        s.apply(&c)?
                    }
                };
            }
            store(dir, &s)
        }
        x => Err(format!("unknown command {x}\n\n{HELP}")),
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2);
    }
}
