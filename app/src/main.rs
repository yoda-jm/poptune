//! The web editor in a window of its own, for Mac and Windows: the page is the same, drawn by the browser that comes
//! with the system. This side only keeps the projects in a folder (as web/server does) and saves the exports.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::DialogExt;

type R<T> = Result<T, String>;
fn say(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// POPTUNE_SELFTEST=folder: the app tries itself in that folder, writes result.txt and stops (selftest.js).
fn trial() -> Option<PathBuf> {
    std::env::var_os("POPTUNE_SELFTEST").map(PathBuf::from)
}
fn root(app: &AppHandle) -> R<PathBuf> {
    if let Some(d) = trial() {
        return Ok(d.join("projects"));
    }
    // not Documents: a Mac would ask for a permission
    let p = app.path();
    Ok(p.audio_dir().or_else(|_| p.home_dir()).map_err(say)?.join("PopTune"))
}

/// Letters, digits and plain punctuation; never a path. The names web/server accepts.
fn plain(s: &str) -> bool {
    let n = s.chars().count();
    (1..=140).contains(&n)
        && !s.starts_with('.')
        && s.chars().all(|c| c.is_alphanumeric() || "_()+#&,'. -".contains(c) || ('\u{300}'..='\u{36f}').contains(&c))
}
fn known(part: &str) -> bool {
    ["project.json", "analysis.json", "history.json", "source.wav", "source.aif", "source.aiff", "source.aifc"].contains(&part)
}
fn place(app: &AppHandle, name: &str, part: &str) -> R<PathBuf> {
    if !plain(name) || !known(part) {
        return Err("bad name".into());
    }
    Ok(root(app)?.join(format!("{name}.poptune")).join(part))
}

#[derive(serde::Serialize)]
struct Entry {
    name: String,
    time: f64,
}
#[tauri::command(async)]
fn list(app: AppHandle) -> R<Vec<Entry>> {
    let Ok(dir) = std::fs::read_dir(root(&app)?) else { return Ok(vec![]) };
    let mut v: Vec<Entry> = dir
        .flatten()
        .filter_map(|d| {
            let name = d.file_name().to_str()?.strip_suffix(".poptune")?.to_string();
            let t = d.path().join("project.json").metadata().ok()?.modified().ok()?;
            Some(Entry { name, time: t.duration_since(UNIX_EPOCH).ok()?.as_millis() as f64 })
        })
        .collect();
    v.sort_by(|a, b| b.time.total_cmp(&a.time));
    Ok(v)
}
#[tauri::command(async)]
fn get(app: AppHandle, name: String, part: String) -> R<Response> {
    std::fs::read(place(&app, &name, &part)?).map(Response::new).map_err(say)
}
#[tauri::command(async)]
fn exists(app: AppHandle, name: String, part: String) -> R<bool> {
    Ok(place(&app, &name, &part)?.is_file())
}

/// A header of the call: file names are percent-encoded.
fn header(r: &Request, key: &str) -> R<String> {
    let s = r.headers().get(key).and_then(|v| v.to_str().ok()).ok_or("missing header")?;
    let mut out = vec![];
    let mut b = s.bytes();
    while let Some(c) = b.next() {
        out.push(if c == b'%' {
            let h = [b.next(), b.next()].map(|x| x.and_then(|x| (x as char).to_digit(16)));
            let [Some(h), Some(l)] = h else { return Err("bad header".into()) };
            (h * 16 + l) as u8
        } else {
            c
        });
    }
    String::from_utf8(out).map_err(say)
}
fn bytes<'a>(r: &'a Request) -> R<&'a [u8]> {
    match r.body() {
        InvokeBody::Raw(b) => Ok(b),
        _ => Err("bytes expected".into()),
    }
}
/// Whole or not at all.
fn write(to: &Path, b: &[u8]) -> R<()> {
    let part = to.with_extension("part");
    std::fs::write(&part, b).and_then(|_| std::fs::rename(&part, to)).map_err(say)
}
/// False when the source is there already: it is never written over.
#[tauri::command(async)]
fn put(app: AppHandle, request: Request) -> R<bool> {
    let part = header(&request, "part")?;
    let to = place(&app, &header(&request, "name")?, &part)?;
    if part.starts_with("source") && to.exists() {
        return Ok(false);
    }
    std::fs::create_dir_all(to.parent().unwrap()).map_err(say)?;
    write(&to, bytes(&request)?)?;
    Ok(true)
}
/// Asks where to save an export. False when the person gives up.
#[tauri::command(async)]
fn save(app: AppHandle, request: Request) -> R<bool> {
    let name = header(&request, "name")?;
    if !plain(&name) {
        return Err("bad name".into());
    }
    let to = match trial() {
        Some(d) => d.join(&name),
        None => {
            let ext = name.rsplit('.').next().unwrap_or("wav").to_string();
            match app.dialog().file().set_file_name(&name).add_filter(ext.to_uppercase(), &[&ext]).blocking_save_file() {
                Some(f) => f.into_path().map_err(say)?,
                None => return Ok(false),
            }
        }
    };
    std::fs::write(to, bytes(&request)?).map_err(say)?;
    Ok(true)
}
#[tauri::command(async)]
fn folder(app: AppHandle) -> R<()> {
    let d = root(&app)?;
    std::fs::create_dir_all(&d).map_err(say)?;
    let open = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    std::process::Command::new(open).arg(d).spawn().map(|_| ()).map_err(say)
}
#[tauri::command(async)]
fn tried(app: AppHandle, ok: bool, text: String) {
    if let Some(d) = trial() {
        println!("{text}");
        let _ = std::fs::write(d.join("result.txt"), format!("{}\n{text}\n", if ok { "OK" } else { "FAILED" }));
        // time for a picture of the window
        std::thread::sleep(std::time::Duration::from_secs(if ok { 12 } else { 1 }));
        app.exit(!ok as i32);
    }
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![list, get, exists, put, save, folder, tried])
        .on_page_load(|w, p| {
            if trial().is_some() && p.event() == tauri::webview::PageLoadEvent::Finished {
                let _ = w.eval(include_str!("../selftest.js"));
            }
        });
    // no Edit menu: Cmd+Z, Cmd+A and the others belong to the notes
    #[cfg(target_os = "macos")]
    let app = app.menu(|h| {
        use tauri::menu::{AboutMetadata, MenuBuilder, SubmenuBuilder};
        let own = SubmenuBuilder::new(h, "PopTune")
            .about(Some(AboutMetadata::default()))
            .separator()
            .hide()
            .hide_others()
            .show_all()
            .separator()
            .quit()
            .build()?;
        let window = SubmenuBuilder::new(h, "Window").minimize().fullscreen().close_window().build()?;
        MenuBuilder::new(h).items(&[&own, &window]).build()
    });
    app.run(tauri::generate_context!()).expect("PopTune could not start");
}
