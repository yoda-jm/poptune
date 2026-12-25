//! The plugin's window: the drawing and the gestures of the web editor (web/editor/src/draw.ts, pointer.ts), in egui.

use crate::engine::{Msg, Play, Shared, State, View, PEAK};
use crate::space::{Frame, Space};
use crate::Settings;
use nih_plug::prelude::*;
use nih_plug_egui::egui::{self, pos2, vec2, Align2, Color32, CursorIcon, FontId, Key, Pos2, Rect, RichText, Sense, Stroke, StrokeKind};
use nih_plug_egui::{create_egui_editor, resizable_window::ResizableWindow};
use poptune_core::command::{Command, SCALES};
use poptune_core::{Note, Track};
use std::collections::BTreeSet;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

const fn c(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}
const BG: Color32 = c(0x101716);
const PANEL: Color32 = c(0x18211f);
const WHITE: Color32 = c(0x1d2625);
const BLACK: Color32 = c(0x141b1a);
const LINE: Color32 = c(0x2b3735);
const BAR_LINE: Color32 = c(0x3d4d4a);
const WAVE: Color32 = c(0x33443f);
const NOTE: Color32 = c(0x26705f);
const SEL: Color32 = c(0x47c7ae);
const LIGHT: Color32 = c(0x8fe3d2);
const RIM: Color32 = c(0x4fa08f);
const CURVE: Color32 = c(0xe6f5f1);
const TEXT: Color32 = c(0xc9d6d3);
const DIM: Color32 = c(0x7f918d);
const HEAD_LINE: Color32 = c(0xf4f7f6);
const WARN: Color32 = c(0xffb35e);
const BREATH: Color32 = c(0xd9a45b);
const SIBILANT: Color32 = c(0x7f9fe8);
/// height of the strip of the breaths and sibilants, at the bottom
const STRIP: f32 = 15.0;

const KEYS: f32 = 46.0;
const RULER: f32 = 24.0;
const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
const GRID: [&str; 11] = ["1/1", "1/2", "1/4", "1/8", "1/16", "1/32", "1/2T", "1/4T", "1/8T", "1/16T", "1/32T"];

fn pitch(m: i32) -> String {
    format!("{}{}", NAMES[m.rem_euclid(12) as usize], m.div_euclid(12) - 1)
}
fn black(m: i32) -> bool {
    matches!(m.rem_euclid(12), 1 | 3 | 6 | 8 | 10)
}

#[derive(Clone, Copy, PartialEq)]
enum Tool {
    Pointer,
    Pencil,
    Scissors,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Spot {
    DriftIn,
    Fine,
    DriftOut,
    Gain,
    Vibrato,
    Formant,
}
impl Spot {
    fn param(self) -> &'static str {
        match self {
            Spot::DriftIn => "driftIn",
            Spot::Fine => "fine",
            Spot::DriftOut => "driftOut",
            Spot::Gain => "gain",
            Spot::Vibrato => "vibrato",
            Spot::Formant => "formant",
        }
    }
    fn value(self, n: &Note) -> f64 {
        match self {
            Spot::DriftIn => n.drift_in as f64,
            Spot::Fine => n.dev(),
            Spot::DriftOut => n.drift_out as f64,
            Spot::Gain => n.gain,
            Spot::Vibrato => n.vibrato as f64,
            Spot::Formant => n.formant as f64,
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum On {
    Spot(Spot),
    Left,
    Right,
    Note,
}
enum Drag {
    Band { from: Pos2, before: BTreeSet<String> },
    Draw { from: Pos2 },
    Spot { id: String, spot: Spot, sum: f64 },
    Edge { id: String, left: bool, from: Pos2, at: i64 },
    /// a breath or a sibilant: its place in the source
    Noise { at: i64, sum: f64 },
    Body { id: String, from: Pos2, at: i64, along_x: Option<bool>, alone: bool, moved: bool },
}

struct Ui {
    fr: bool,
    /// revision of the notes the selection was made on
    rev: u64,
    ready: bool,
    saves: u32,
    sel: BTreeSet<String>,
    tool: Tool,
    /// samples at the left, per point; pitch at the top, points per semitone
    t0: f64,
    spp: f64,
    top: f64,
    lane: f32,
    drag: Option<Drag>,
    /// (number of the error, seconds until it goes)
    error: (u32, f64),
    follow: bool,
    space: Arc<Space>,
}

pub fn open(params: Arc<Settings>) -> Option<Box<dyn Editor>> {
    let lang = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|k| std::env::var(k).ok()).find(|v| !v.is_empty());
    let space = Arc::new(Space::default());
    let ui = Ui {
        fr: lang.is_some_and(|l| l.starts_with("fr")),
        rev: 0,
        ready: false,
        saves: params.store.0.saves.load(Relaxed),
        sel: BTreeSet::new(),
        tool: Tool::Pointer,
        t0: 0.0,
        spp: 200.0,
        top: 72.0,
        lane: 14.0,
        drag: None,
        error: (params.store.0.view.load().error.0, 0.0),
        follow: true,
        space: space.clone(),
    };
    let state = params.window.clone();
    let inner = create_egui_editor(
        state.clone(),
        ui,
        |ctx, _| {
            let mut v = egui::Visuals::dark();
            v.panel_fill = PANEL;
            v.window_fill = PANEL;
            v.override_text_color = Some(TEXT);
            v.selection.bg_fill = NOTE;
            v.widgets.inactive.weak_bg_fill = LINE;
            v.widgets.inactive.bg_fill = LINE;
            v.widgets.hovered.weak_bg_fill = BAR_LINE;
            v.widgets.active.weak_bg_fill = NOTE;
            ctx.set_visuals(v);
        },
        move |ctx, setter, ui| {
            let shared = &params.store.0;
            let saves = shared.saves.load(Relaxed);
            if saves != ui.saves {
                ui.saves = saves;
                setter.begin_set_parameter(&params.edits);
                setter.set_parameter(&params.edits, (params.edits.value() + 1) % 10000);
                setter.end_set_parameter(&params.edits);
            }
            ResizableWindow::new("poptune").min_size(vec2(720.0, 420.0)).show(ctx, &state, |u| ui.show(u, shared));
        },
    )?;
    Some(Box::new(Frame { inner, space }))
}

impl Ui {
    fn tr(&self, fr: &'static str, en: &'static str) -> &'static str {
        if self.fr {
            fr
        } else {
            en
        }
    }

    fn show(&mut self, u: &mut egui::Ui, s: &Shared) {
        let v = s.view.load_full();
        let p = s.play.load_full();
        if v.rev != self.rev {
            self.rev = v.rev;
            self.sel.retain(|i| v.notes.iter().any(|n| &n.id == i));
        }
        if v.error.0 != self.error.0 {
            self.error = (v.error.0, u.input(|i| i.time) + 5.0);
        }
        let all = u.max_rect();
        u.painter().rect_filled(all, 0.0, PANEL);
        let bar = Rect::from_min_size(all.min, vec2(all.width(), 38.0));
        let side = Rect::from_min_max(pos2(all.right() - 214.0, bar.bottom()), pos2(all.right(), all.bottom()));
        let foot = Rect::from_min_max(pos2(all.left(), all.bottom() - 24.0), pos2(side.left(), all.bottom()));
        let scroll = Rect::from_min_max(pos2(all.left() + KEYS, foot.top() - 12.0), pos2(side.left(), foot.top()));
        let board = Rect::from_min_max(bar.left_bottom(), pos2(side.left(), scroll.top()));
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        self.bar(&mut u.new_child(egui::UiBuilder::new().max_rect(bar.shrink2(vec2(8.0, 4.0))).layout(layout)), s, &v);
        self.side(&mut u.new_child(egui::UiBuilder::new().max_rect(side.shrink(10.0)).layout(egui::Layout::top_down(egui::Align::Min))), s, &v);
        self.board(u, board, s, &v, &p);
        self.scroll(u, scroll, board, &v);
        self.foot(&mut u.new_child(egui::UiBuilder::new().max_rect(foot.shrink2(vec2(8.0, 2.0))).layout(layout)), s, &v);
        self.keys(u, s, &v);
    }

    // ---- around the board

    fn bar(&mut self, u: &mut egui::Ui, s: &Shared, v: &View) {
        let busy = matches!(v.state, State::Armed | State::Capturing(_));
        let some = v.frames > 0;
        let label = if busy {
            self.tr("Arrêter la capture", "Stop capturing")
        } else if some {
            self.tr("Capturer encore", "Capture again")
        } else {
            self.tr("Capturer", "Capture")
        };
        let b = egui::Button::new(RichText::new(label).strong().color(HEAD_LINE)).fill(if busy { c(0x8a2f2a) } else { NOTE });
        if u.add_enabled(v.state != State::Analysing, b).clicked() {
            s.send(if busy { Msg::Disarm } else { Msg::Arm });
        }
        u.separator();
        let on = v.state == State::Ready;
        for (t, name, tip) in [
            (Tool::Pointer, self.tr("Pointeur", "Pointer"), self.tr("Déplacer et corriger", "Move and correct")),
            (Tool::Pencil, self.tr("Crayon", "Pencil"), self.tr("Ajouter une note", "Add a note")),
            (Tool::Scissors, self.tr("Ciseaux", "Scissors"), self.tr("Couper une note", "Cut a note")),
        ] {
            if u.add_enabled(on, egui::SelectableLabel::new(self.tool == t, name)).on_hover_text(tip).clicked() {
                self.tool = t;
            }
        }
        if u.add_enabled(on && self.sel.len() > 1, egui::Button::new(self.tr("Joindre", "Join"))).clicked() {
            s.send(Msg::Edit(Command::Join { ids: self.ids() }));
        }
        u.separator();
        for (back, name, n) in [(true, self.tr("Annuler", "Undo"), v.depth.0), (false, self.tr("Rétablir", "Redo"), v.depth.1)] {
            if u.add_enabled(on && n > 0, egui::Button::new(name)).clicked() {
                s.send(Msg::Undo(back));
            }
        }
        u.separator();
        let hearing = s.hear.load(Relaxed) >= 0;
        let stopped = !s.playing.load(Relaxed);
        let tip = self.tr("Ardour arrêté : joue la sélection en boucle, ou tout", "With the host stopped: plays the selection in a loop, or everything");
        if u.add_enabled(on && stopped, egui::SelectableLabel::new(hearing, self.tr("Écouter", "Listen"))).on_hover_text(tip).clicked() {
            self.listen(s, v);
        }
        let mut o = s.original.load(Relaxed);
        if u.checkbox(&mut o, self.tr("Son d'origine", "Original sound")).changed() {
            s.original.store(o, Relaxed);
        }
    }

    fn listen(&self, s: &Shared, v: &View) {
        if s.hear.load(Relaxed) >= 0 {
            return s.hear.store(-1, Relaxed);
        }
        let sel = || v.notes.iter().filter(|n| self.sel.contains(&n.id));
        let (a, b) = match (sel().map(|n| n.start).min(), sel().map(|n| n.end()).max()) {
            (Some(a), Some(b)) => (a, b),
            _ => (0, v.frames as i64),
        };
        s.hear_from.store(a, Relaxed);
        s.hear_to.store(b, Relaxed);
        s.hear.store(a, Relaxed);
    }

    fn foot(&mut self, u: &mut egui::Ui, s: &Shared, v: &View) {
        let (mut text, mut color) = (String::new(), DIM);
        let rate = s.rate.load(Relaxed);
        if u.input(|i| i.time) < self.error.1 {
            text = match v.error.1.as_str() {
                "nothing heard" => self.tr("Rien entendu : la piste était muette pendant la capture.", "Nothing heard: the track was silent.").into(),
                "capture incomplete" => self.tr("La capture a perdu du son, il faut la refaire.", "The capture lost some sound: capture again.").into(),
                "too close to the edge of the note" => self.tr("Trop près du bord de la note.", "Too close to the edge of the note.").into(),
                "select notes that follow each other" => self.tr("Sélectionner des notes qui se suivent.", "Select notes that follow each other.").into(),
                e => e.into(),
            };
            color = WARN;
        } else if v.state == State::Missing {
            text = self.tr("Les corrections sont là, le son capturé n'est pas sur cet ordinateur : capturer la piste une fois les remet en place.", "The corrections are here, the captured sound is not on this computer: capture the track once to get them back.").into();
            color = WARN;
        } else if v.state == State::Ready && rate != 0 && v.rate != rate {
            text = self.tr("La session a changé de fréquence d'échantillonnage : capturer à nouveau.", "The sample rate of the session has changed: capture again.").into();
            color = WARN;
        } else if v.state == State::Ready && s.differs.load(Relaxed) {
            text = self.tr("Ici la piste a changé depuis la capture : on entend son propre son. Capturer à nouveau.", "The track has changed here since the capture: its own sound is heard. Capture again.").into();
            color = WARN;
        } else if v.state == State::Ready {
            let n = self.sel.len();
            text = match (n, v.notes.iter().find(|n| self.sel.contains(&n.id))) {
                (1, Some(n)) => format!("{}  {:+.0} cents   {:.2} s", pitch(n.lane()), n.dev(), n.len as f64 / v.rate as f64),
                (0, _) => format!("{} notes", v.notes.len()),
                _ => format!("{n} / {} notes", v.notes.len()),
            };
        }
        u.add(egui::Label::new(RichText::new(text).size(12.0).color(color)).truncate());
    }

    #[allow(clippy::too_many_arguments)]
    fn slider(&self, u: &mut egui::Ui, s: &Shared, label: &str, mut value: f64, range: std::ops::RangeInclusive<f64>, rest: f64, cmd: impl Fn(f64) -> Command) {
        u.label(RichText::new(label).size(12.0).color(DIM));
        u.spacing_mut().slider_width = 130.0;
        let r = u.add(egui::Slider::new(&mut value, range).step_by(1.0));
        if r.double_clicked() {
            s.send(Msg::End(false));
            s.send(Msg::Edit(cmd(rest)));
            return;
        }
        let held = r.dragged() || r.drag_stopped();
        if r.changed() {
            s.send(if held { Msg::Preview(cmd(value)) } else { Msg::Edit(cmd(value)) });
        }
        if r.drag_stopped() {
            s.send(Msg::End(true));
        }
    }

    fn side(&mut self, u: &mut egui::Ui, s: &Shared, v: &View) {
        if v.state != State::Ready {
            u.disable();
        }
        let ids = self.scope(v);
        let some: Vec<&Note> = v.notes.iter().filter(|n| self.sel.is_empty() || self.sel.contains(&n.id)).collect();
        let mean = |f: &dyn Fn(&Note) -> f64| (some.iter().map(|n| f(n)).sum::<f64>() / some.len().max(1) as f64).round();
        let head = match self.sel.len() {
            0 => self.tr("Toutes les notes", "Every note").to_string(),
            1 => self.tr("Une note", "One note").to_string(),
            n => format!("{n} notes"),
        };
        u.label(RichText::new(head).strong());
        u.add_space(6.0);
        self.slider(u, s, self.tr("Correction de hauteur", "Pitch correction"), mean(&|n| n.corr as f64), 0.0..=100.0, 0.0, |x| Command::Correct { ids: ids.clone(), amount: x as i32 });
        u.horizontal(|u| {
            if u.button(self.tr("Juste", "Perfect")).on_hover_text(self.tr("Mettre à la hauteur juste", "Set to perfect pitch")).clicked() {
                s.send(Msg::Edit(Command::Perfect { ids: ids.clone() }));
            }
            if u.button(self.tr("D'origine", "Original")).on_hover_text(self.tr("Remettre la hauteur d'origine", "Set to original pitch")).clicked() {
                s.send(Msg::Edit(Command::Original { ids: ids.clone() }));
            }
        });
        if u.button(self.tr("Réinitialiser la courbe", "Reset pitch curve")).clicked() {
            s.send(Msg::Edit(Command::ResetCurve { ids: ids.clone() }));
        }
        u.add_space(6.0);
        self.slider(u, s, self.tr("Gain (dB)", "Gain (dB)"), mean(&|n| n.gain), -30.0..=30.0, 0.0, |x| Command::Param { ids: ids.clone(), name: "gain".into(), by: 0.0, to: Some(x) });
        match &v.noises {
            None => {
                if u.button(self.tr("Repérer souffles et sifflantes", "Find breaths and sibilants")).clicked() {
                    s.send(Msg::Edit(Command::FindNoises));
                }
            }
            Some(list) if list.is_empty() => {
                u.label(RichText::new(self.tr("Ni souffle ni sifflante trouvés", "No breath or sibilant found")).size(12.0).color(DIM));
            }
            Some(list) => {
                for (kind, name) in [("breath", self.tr("Souffles (dB)", "Breaths (dB)")), ("sibilant", self.tr("Sifflantes (dB)", "Sibilants (dB)"))] {
                    let g: Vec<f64> = list.iter().filter(|z| z.kind == kind).map(|z| z.gain).collect();
                    if !g.is_empty() {
                        let mean = (g.iter().sum::<f64>() / g.len() as f64).round();
                        self.slider(u, s, name, mean, -30.0..=30.0, 0.0, |x| Command::Noise { kind: Some(kind.into()), at: None, by: 0.0, to: Some(x) });
                    }
                }
            }
        }
        u.add_space(8.0);
        u.separator();
        let t = v.track.clone();
        let track = |f: &dyn Fn(&mut Track)| {
            let mut t = t.clone();
            f(&mut t);
            Command::Track { track: t }
        };
        u.label(RichText::new(self.tr("Quantifier sur la gamme", "Scale quantize")).size(12.0).color(DIM));
        u.horizontal(|u| {
            let root = t.scale_root.map_or(self.tr("Non", "Off"), |r| NAMES[r as usize % 12]);
            egui::ComboBox::from_id_salt("root").width(46.0).selected_text(root).show_ui(u, |u| {
                for r in std::iter::once(None).chain((0..12).map(Some)) {
                    let name = r.map_or(self.tr("Non", "Off"), |r: u8| NAMES[r as usize]);
                    if u.selectable_label(t.scale_root == r, name).clicked() {
                        s.send(Msg::Edit(track(&|t| t.scale_root = r)));
                    }
                }
            });
            egui::ComboBox::from_id_salt("scale").width(84.0).selected_text(self.scale(&t.scale)).show_ui(u, |u| {
                for (k, _) in SCALES {
                    if u.selectable_label(t.scale == *k, self.scale(k)).clicked() {
                        s.send(Msg::Edit(track(&|t| t.scale = k.to_string())));
                    }
                }
            });
            if u.button("Q").clicked() {
                s.send(Msg::Edit(Command::ScaleQuantize { ids: ids.clone() }));
            }
        });
        u.add_space(6.0);
        u.label(RichText::new(self.tr("Quantifier le temps", "Time quantize")).size(12.0).color(DIM));
        u.horizontal(|u| {
            let name = |g: &str| if g == "off" { self.tr("Non", "Off").to_string() } else { g.to_string() };
            egui::ComboBox::from_id_salt("time").width(84.0).selected_text(name(&t.time_quantize)).show_ui(u, |u| {
                for g in std::iter::once("off").chain(GRID) {
                    if u.selectable_label(t.time_quantize == g, name(g)).clicked() {
                        s.send(Msg::Edit(track(&|t| t.time_quantize = g.to_string())));
                    }
                }
            });
            if u.button("Q").clicked() {
                s.send(Msg::Edit(Command::TimeQuantize { ids: ids.clone(), around: false }));
            }
        });
        u.add_space(8.0);
        u.separator();
        u.label(RichText::new(self.tr("Méthode", "Method")).size(12.0).color(DIM));
        u.horizontal(|u| {
            for (k, name) in [("psola", "PSOLA"), ("world", "WORLD")] {
                if u.selectable_label(t.engine == k, name).clicked() && t.engine != k {
                    s.send(Msg::Edit(track(&|t| t.engine = k.to_string())));
                }
            }
        });
        u.add_space(8.0);
        if u.button(self.tr("Tout réinitialiser", "Reset everything")).clicked() {
            s.send(Msg::Edit(Command::ResetAll));
        }
    }
    fn scale(&self, k: &str) -> &'static str {
        match k {
            "major" => self.tr("Majeur", "Major"),
            "minor" => self.tr("Mineur", "Minor"),
            "harmonicMinor" => self.tr("Mineur harmonique", "Harmonic minor"),
            "melodicMinor" => self.tr("Mineur mélodique", "Melodic minor"),
            "dorian" => self.tr("Dorien", "Dorian"),
            "phrygian" => self.tr("Phrygien", "Phrygian"),
            "lydian" => self.tr("Lydien", "Lydian"),
            "mixolydian" => self.tr("Mixolydien", "Mixolydian"),
            "locrian" => self.tr("Locrien", "Locrian"),
            "majorPentatonic" => self.tr("Pentatonique majeur", "Major pentatonic"),
            "minorPentatonic" => self.tr("Pentatonique mineur", "Minor pentatonic"),
            "blues" => "Blues",
            _ => self.tr("Chromatique", "Chromatic"),
        }
    }

    fn ids(&self) -> Vec<String> {
        self.sel.iter().cloned().collect()
    }
    /// the selection, or every note
    fn scope(&self, v: &View) -> Vec<String> {
        if self.sel.is_empty() {
            v.notes.iter().map(|n| n.id.clone()).collect()
        } else {
            self.ids()
        }
    }

    // ---- geometry

    fn x(&self, r: Rect, t: f64) -> f32 {
        r.left() + KEYS + ((t - self.t0) / self.spp) as f32
    }
    fn t(&self, r: Rect, x: f32) -> f64 {
        self.t0 + (x - r.left() - KEYS) as f64 * self.spp
    }
    fn y(&self, r: Rect, m: f64) -> f32 {
        r.top() + RULER + (self.top - m) as f32 * self.lane
    }
    fn m(&self, r: Rect, y: f32) -> f64 {
        self.top - ((y - r.top() - RULER) / self.lane) as f64
    }
    fn fit(&self, r: Rect, v: &View) -> f64 {
        (v.frames as f64 / (r.width() - KEYS - 10.0).max(100.0) as f64).max(1.0)
    }
    fn hold(&mut self, r: Rect, v: &View) {
        self.spp = self.spp.clamp(0.01 * v.rate.max(1) as f64 / r.width() as f64, self.fit(r, v));
        let span = (r.width() - KEYS) as f64 * self.spp;
        self.t0 = self.t0.min(v.frames as f64 - 0.5 * span).max(0.0);
        let lanes = ((r.height() - RULER) / self.lane) as f64;
        self.top = self.top.clamp((24.0 + lanes).min(127.0), 127.0);
    }
    fn whole(&mut self, r: Rect, v: &View) {
        self.spp = self.fit(r, v);
        self.t0 = 0.0;
        let lanes = v.notes.iter().map(|n| n.lane());
        if let (Some(a), Some(b)) = (lanes.clone().min(), lanes.max()) {
            self.lane = ((r.height() - RULER) / (b - a + 5) as f32).clamp(6.0, 28.0);
            self.top = (a + b) as f64 / 2.0 + ((r.height() - RULER) / self.lane) as f64 / 2.0;
        }
        self.hold(r, v);
    }
    /// The note, one lane high at the pitch heard, and its part inside its lane.
    fn boxed(&self, r: Rect, n: &Note) -> (Rect, Rect) {
        let (x0, x1) = (self.x(r, n.start as f64), self.x(r, n.end() as f64));
        let y = self.y(r, n.centre()) - self.lane / 2.0;
        let b = Rect::from_min_max(pos2(x0, y), pos2(x1.max(x0 + 2.0), y + self.lane));
        let l = self.y(r, n.lane() as f64) - self.lane / 2.0;
        let f = Rect::from_min_max(pos2(b.left(), y.max(l)), pos2(b.right(), (y + self.lane).min(l + self.lane)));
        (b, f)
    }
    fn spots(b: Rect) -> [(Spot, Pos2); 6] {
        let (t, u) = (b.top() - 9.0, b.bottom() + 9.0);
        let (l, m, r) = (b.left() + 5.0, b.center().x, b.right() - 5.0);
        let gap = (14.0 - (m - l)).max(0.0);
        [
            (Spot::DriftIn, pos2(l - gap, t)),
            (Spot::Fine, pos2(m, t)),
            (Spot::DriftOut, pos2(r + gap, t)),
            (Spot::Gain, pos2(l - gap, u)),
            (Spot::Vibrato, pos2(m, u)),
            (Spot::Formant, pos2(r + gap, u)),
        ]
    }
    fn hit<'a>(&self, r: Rect, v: &'a View, p: Pos2) -> Option<(&'a Note, On)> {
        for n in v.notes.iter().filter(|n| self.sel.contains(&n.id)) {
            for (s, q) in Self::spots(self.boxed(r, n).0) {
                if q.distance(p) <= 7.0 {
                    return Some((n, On::Spot(s)));
                }
            }
        }
        let mut near = None;
        for n in &v.notes {
            let b = self.boxed(r, n).0;
            if p.y < b.top() || p.y >= b.bottom() || p.x < b.left() - 3.0 || p.x > b.right() + 3.0 {
                continue;
            }
            let grab = (b.width() / 4.0).min(6.0);
            let on = if p.x < b.left() + grab {
                On::Left
            } else if p.x >= b.right() - grab {
                On::Right
            } else {
                On::Note
            };
            if b.contains(p) {
                return Some((n, on));
            }
            near.get_or_insert((n, on));
        }
        near
    }

    /// The breath or sibilant under a point of the strip.
    fn noise(&self, r: Rect, v: &View, p: Pos2) -> Option<usize> {
        if p.y < r.bottom() - STRIP || p.y >= r.bottom() {
            return None;
        }
        let x = |t: i64| self.x(r, t as f64);
        v.noise_spans.iter().position(|&(a, b)| p.x >= x(a) - 2.0 && p.x < x(b).max(x(a) + 6.0))
    }

    fn step(&self, t: &Track, rate: f64) -> (f64, f64, f64) {
        let q = 60.0 / t.bpm.max(1.0) * rate;
        let beat = q * 4.0 / t.meter[1].max(1) as f64;
        let bar = beat * t.meter[0].max(1) as f64;
        let fine = [bar, beat, q / 2.0, q / 4.0, q / 8.0, q / 16.0].into_iter().rfind(|s| s / self.spp >= 10.0);
        (bar, beat, fine.unwrap_or_else(|| bar * 2f64.powf((10.0 * self.spp / bar).log2().ceil().max(0.0))))
    }
    fn snap(&self, v: &View, t: f64, free: bool) -> i64 {
        let s = self.step(&v.track, v.rate as f64).2;
        let f = v.track.first_beat as f64;
        (if free { t } else { f + ((t - f) / s).round() * s }).round() as i64
    }

    // ---- the board

    fn board(&mut self, u: &mut egui::Ui, r: Rect, s: &Shared, v: &View, p: &Play) {
        let resp = u.interact(r, u.id().with("board"), Sense::click_and_drag());
        if v.state == State::Ready && !self.ready {
            self.whole(r, v);
            // a long take opens on its first seconds
            self.spp = self.spp.min(15.0 * v.rate as f64 / r.width() as f64);
        }
        self.ready = v.state == State::Ready;
        let shown = v.frames > 0 && !matches!(v.state, State::Analysing);
        if v.state == State::Ready {
            self.wheel(u, r, v, &resp);
            self.gestures(u, r, s, v, &resp);
        }
        let g = u.painter_at(r);
        g.rect_filled(r, 0.0, BG);
        let inner = Rect::from_min_max(pos2(r.left() + KEYS, r.top() + RULER), r.max);
        if shown {
            self.follow(s, v, r);
            self.draw(&u.painter_at(inner), r, inner, v, p, resp.hover_pos());
            self.ruler(&u.painter_at(Rect::from_min_max(pos2(inner.left(), r.top()), r.right_bottom())), r, v);
            self.keyboard(&u.painter_at(Rect::from_min_max(pos2(r.left(), inner.top()), inner.left_bottom())), r, v);
            let at = if s.playing.load(Relaxed) { s.pos.load(Relaxed) - v.start } else { s.hear.load(Relaxed) };
            if at >= 0 {
                let x = self.x(r, at as f64);
                if x >= inner.left() {
                    g.vline(x, r.y_range(), Stroke::new(1.0f32, HEAD_LINE));
                }
            }
            if let Some(q) = resp.hover_pos().filter(|_| v.state == State::Ready) {
                self.tag(&g, r, v, q);
            }
        }
        let text = match v.state {
            State::Empty | State::Missing => self.tr("1. Cliquer sur « Capturer »\n2. Lancer la lecture dans le logiciel, sur la partie à corriger\n3. Arrêter : les notes apparaissent ici", "1. Click “Capture”\n2. Play the part to correct in the host\n3. Stop: the notes appear here").to_string(),
            State::Armed => self.tr("Prêt : lancer la lecture sur la partie à corriger", "Ready: play the part to correct").to_string(),
            State::Capturing(t) => format!("{} {}:{:02}\n{}", self.tr("Capture en cours", "Capturing"), t as u32 / 60, t as u32 % 60, self.tr("Arrêter la lecture pour voir les notes", "Stop the host to see the notes")),
            State::Analysing => self.tr("Préparation des notes…", "Preparing the notes…").to_string(),
            State::Ready => String::new(),
        };
        if !text.is_empty() {
            let gal = u.painter().layout(text, FontId::proportional(17.0), TEXT, r.width() - 40.0);
            let b = Rect::from_center_size(r.center(), gal.size() + vec2(40.0, 28.0));
            g.rect_filled(b, 8.0, Color32::from_rgba_unmultiplied(16, 23, 22, 235));
            g.galley(b.min + vec2(20.0, 14.0), gal, TEXT);
        }
    }

    fn scroll(&mut self, u: &mut egui::Ui, r: Rect, board: Rect, v: &View) {
        if v.state != State::Ready || v.frames == 0 {
            return;
        }
        let per = v.frames as f64 / r.width() as f64;
        let w = ((r.width() as f64 * self.spp / per) as f32).clamp(24.0, r.width());
        let resp = u.interact(r, u.id().with("scroll"), Sense::click_and_drag());
        if let Some(q) = resp.interact_pointer_pos() {
            self.t0 = (q.x - r.left() - w / 2.0) as f64 * per;
            self.hold(board, v);
        }
        let thumb = Rect::from_min_size(pos2(r.left() + (self.t0 / per) as f32, r.top() + 2.0), vec2(w, r.height() - 4.0));
        u.painter_at(r).rect_filled(thumb, 4.0, if resp.hovered() || resp.dragged() { DIM } else { c(0x4a5c58) });
    }

    fn follow(&mut self, s: &Shared, v: &View, r: Rect) {
        if !self.follow || self.drag.is_some() || !s.playing.load(Relaxed) {
            return;
        }
        let at = (s.pos.load(Relaxed) - v.start) as f64;
        let span = (r.width() - KEYS) as f64 * self.spp;
        if at >= 0.0 && at < v.frames as f64 && (at < self.t0 || at > self.t0 + 0.95 * span) {
            self.t0 = at - 0.1 * span;
            self.hold(r, v);
        }
    }

    fn draw(&self, g: &egui::Painter, r: Rect, inner: Rect, v: &View, p: &Play, hover: Option<Pos2>) {
        let mut m = self.m(r, r.bottom()).floor() as i32 - 1;
        while m as f64 <= self.top + 1.0 {
            let y = self.y(r, m as f64) - self.lane / 2.0;
            g.rect_filled(Rect::from_min_size(pos2(inner.left(), y), vec2(inner.width(), self.lane)), 0.0, if black(m) { BLACK } else { WHITE });
            if matches!(m.rem_euclid(12), 0 | 5) {
                g.hline(inner.x_range(), y + self.lane, Stroke::new(1.0f32, LINE));
            }
            m += 1;
        }
        for (t, k) in self.marks(r, v) {
            let col = if k == 2 { BAR_LINE } else { LINE };
            g.vline(self.x(r, t), inner.y_range(), Stroke::new(1.0f32, if k == 0 { col.gamma_multiply(0.6) } else { col }));
        }
        // the sound heard
        if p.out.len() == v.frames {
            let (mid, amp) = (inner.center().y, 0.36 * inner.height());
            let mut x = inner.left();
            while x < inner.right() {
                let a = self.t(r, x).max(0.0) as usize;
                let b = (self.t(r, x + 1.0).max(0.0) as usize).max(a + 1).min(p.out.len());
                if a >= p.out.len() {
                    break;
                }
                let (lo, hi) = if b - a > 2 * PEAK {
                    p.peaks[a / PEAK..(b / PEAK).min(p.peaks.len())].iter().fold((0f32, 0f32), |m, q| (m.0.min(q.0), m.1.max(q.1)))
                } else {
                    p.out[a..b].iter().fold((0f32, 0f32), |m, q| (m.0.min(*q), m.1.max(*q)))
                };
                g.vline(x + 0.5, mid - hi * amp..=mid - lo * amp + 1.0, Stroke::new(1.0f32, WAVE));
                x += 1.0;
            }
        }
        let (t0, t1) = (self.t(r, inner.left()), self.t(r, inner.right()));
        let shown: Vec<usize> = (0..v.notes.len()).filter(|&i| (v.notes[i].start as f64) < t1 && v.notes[i].end() as f64 > t0).collect();
        for &i in &shown {
            let n = &v.notes[i];
            let on = self.sel.contains(&n.id);
            let (b, f) = self.boxed(r, n);
            g.rect_filled(b, 0.0, Color32::from_rgba_unmultiplied(9, 14, 13, 184));
            g.rect_filled(f, 0.0, if on { SEL } else { NOTE });
            g.rect_stroke(b, 0.0, Stroke::new(1.0f32, if on { LIGHT } else { RIM }), StrokeKind::Inside);
        }
        // the curve, over the note and on to the next one while the voice goes on
        let hop = v.hop.max(1) as i64;
        let stride = ((self.spp / hop as f64) as usize).max(1);
        for &i in &shown {
            let n = &v.notes[i];
            let end = (n.end() + v.rate as i64 / 4).min(v.notes.get(i + 1).map_or(v.frames as i64, |q| q.start));
            let mut line = vec![];
            for k in ((n.start + hop - 1) / hop..=end / hop).step_by(stride) {
                match v.curve.get(k as usize).copied().flatten() {
                    Some(m) => line.push(pos2(self.x(r, (k * hop) as f64), self.y(r, m))),
                    None if k * hop > n.end() => break,
                    None => {
                        g.line(std::mem::take(&mut line), Stroke::new(1.3f32, CURVE));
                    }
                }
            }
            g.line(line, Stroke::new(1.3f32, CURVE));
        }
        for n in shown.iter().map(|&i| &v.notes[i]).filter(|n| self.sel.contains(&n.id)) {
            for (s, q) in Self::spots(self.boxed(r, n).0) {
                let held = matches!(&self.drag, Some(Drag::Spot { id, spot, .. }) if *id == n.id && *spot == s);
                let over = self.drag.is_none() && hover.is_some_and(|h| h.distance(q) < 7.0);
                g.circle(q, 4.0, if held || over { LIGHT } else { c(0x1c4a44) }, Stroke::new(1.2f32, SEL));
            }
        }
        let over = hover.and_then(|h| self.noise(r, v, h));
        for (i, (z, &(a, b))) in v.noises.iter().flatten().zip(&v.noise_spans).enumerate() {
            if (b as f64) < t0 || a as f64 > t1 {
                continue;
            }
            let col = if z.kind == "breath" { BREATH } else { SIBILANT };
            let x = self.x(r, a as f64);
            let x1 = self.x(r, b as f64).max(x + 2.0);
            let y = inner.bottom() - STRIP;
            g.rect_filled(Rect::from_min_max(pos2(x, inner.top()), pos2(x1, y)), 0.0, col.gamma_multiply(0.1));
            let held = match &self.drag {
                Some(Drag::Noise { at, .. }) => *at == z.start,
                d => d.is_none() && over == Some(i),
            };
            g.rect_filled(Rect::from_min_max(pos2(x, y), pos2(x1, inner.bottom() - 1.0)), 0.0, if held { col } else { col.gamma_multiply(0.7) });
            if z.gain != 0.0 && x1 - x > 18.0 {
                g.text(pos2(x + 3.0, y + STRIP / 2.0), Align2::LEFT_CENTER, format!("{:+.0}", z.gain), FontId::proportional(10.0), BG);
            }
        }
        let from = match &self.drag {
            Some(Drag::Band { from, .. }) => Some(*from),
            Some(Drag::Draw { from }) => Some(*from),
            _ => None,
        };
        if let (Some(a), Some(b)) = (from, hover.or(g.ctx().pointer_latest_pos())) {
            let q = Rect::from_two_pos(a, b);
            g.rect(q, 0.0, LIGHT.gamma_multiply(0.12), Stroke::new(1.0f32, LIGHT), StrokeKind::Inside);
        }
        if let (Tool::Scissors, Some(h)) = (self.tool, hover) {
            if let Some((n, _)) = self.hit(r, v, h) {
                let t = self.snap(v, self.t(r, h.x), true);
                if t > n.start && t < n.end() {
                    g.vline(h.x, inner.y_range(), Stroke::new(1.0f32, HEAD_LINE));
                }
            }
        }
    }

    /// Lines of the grid in view: 2 = bar, 1 = beat, 0 = finer.
    fn marks(&self, r: Rect, v: &View) -> Vec<(f64, u8)> {
        let (bar, beat, step) = self.step(&v.track, v.rate as f64);
        let f = v.track.first_beat as f64;
        let on = |t: f64, s: f64| ((t - f) / s - ((t - f) / s).round()).abs() < 1e-6;
        let (a, b) = (((self.t0 - f) / step).ceil() as i64, ((self.t(r, r.right()) - f) / step) as i64);
        (a..=b).map(|k| f + k as f64 * step).map(|t| (t, if on(t, bar) { 2 } else { on(t, beat) as u8 })).collect()
    }
    fn ruler(&self, g: &egui::Painter, r: Rect, v: &View) {
        let strip = Rect::from_min_size(r.min, vec2(r.width(), RULER));
        g.rect_filled(strip, 0.0, PANEL);
        let (bar, beat, _) = self.step(&v.track, v.rate as f64);
        let mut last = f32::MIN;
        for (t, k) in self.marks(r, v) {
            let x = self.x(r, t);
            let label = (k == 2 || k == 1 && beat / self.spp > 58.0) && x - last > 57.0;
            g.vline(x, strip.bottom() - if label { 18.0 } else { 5.0 }..=strip.bottom(), Stroke::new(1.0f32, BAR_LINE));
            if label {
                let n = ((t - v.track.first_beat as f64) / bar + 1e-6).floor();
                let q = ((t - v.track.first_beat as f64 - n * bar) / beat).round() as i64;
                let n = n as i64 + 1;
                let text = if q == 0 { n.to_string() } else { format!("{n}.{}", q + 1) };
                g.text(pos2(x + 4.0, strip.top() + 11.0), Align2::LEFT_CENTER, text, FontId::proportional(11.0), TEXT);
                last = x;
            }
        }
    }
    fn keyboard(&self, g: &egui::Painter, r: Rect, v: &View) {
        g.rect_filled(g.clip_rect(), 0.0, c(0xdfe7e5));
        let lit: BTreeSet<i32> = v.notes.iter().filter(|n| self.sel.contains(&n.id)).map(|n| n.lane()).collect();
        let mut m = self.m(r, r.bottom()).floor() as i32 - 1;
        while m as f64 <= self.top + 1.0 {
            let y = self.y(r, m as f64) - self.lane / 2.0;
            let key = |w: f32| Rect::from_min_size(pos2(r.left(), y), vec2(w, self.lane));
            if black(m) {
                g.rect_filled(key(KEYS * 0.6), 0.0, if lit.contains(&m) { c(0x2f9c88) } else { BLACK });
                g.hline(r.left() + KEYS * 0.6..=r.left() + KEYS, y + self.lane / 2.0, Stroke::new(1.0f32, c(0x8d9b98)));
            } else {
                if lit.contains(&m) {
                    g.rect_filled(key(KEYS), 0.0, c(0x6fd0bd));
                }
                if matches!(m.rem_euclid(12), 0 | 5) {
                    g.hline(r.left()..=r.left() + KEYS, y + self.lane, Stroke::new(1.0f32, c(0x8d9b98)));
                }
                if m.rem_euclid(12) == 0 {
                    g.text(pos2(r.left() + KEYS - 3.0, y + self.lane / 2.0), Align2::RIGHT_CENTER, pitch(m), FontId::proportional(10.0), c(0x22302d));
                }
            }
            m += 1;
        }
    }
    /// What the gesture in progress, or the hotspot under the pointer, is worth.
    fn tag(&self, g: &egui::Painter, r: Rect, v: &View, q: Pos2) {
        let note = |id: &str| v.notes.iter().find(|n| n.id == id);
        let name = |s: Spot| match s {
            Spot::DriftIn => self.tr("Dérive au début", "Pitch drift in"),
            Spot::DriftOut => self.tr("Dérive à la fin", "Pitch drift out"),
            Spot::Fine => self.tr("Hauteur fine", "Fine pitch"),
            Spot::Gain => "Gain",
            Spot::Vibrato => "Vibrato",
            Spot::Formant => self.tr("Formants", "Formant shift"),
        };
        let spot = |s: Spot, n: &Note| format!("{}  {:.0}", name(s), s.value(n));
        let noise = |z: &poptune_core::Noise| {
            format!("{}  {:.0} dB", if z.kind == "breath" { self.tr("Souffle", "Breath") } else { self.tr("Sifflante", "Sibilant") }, z.gain)
        };
        let text = match &self.drag {
            Some(Drag::Noise { at, .. }) => v.noises.iter().flatten().find(|z| z.start == *at).map(noise),
            None if self.noise(r, v, q).is_some() => self.noise(r, v, q).and_then(|i| v.noises.as_ref()?.get(i)).map(noise),
            Some(Drag::Spot { id, spot: s, .. }) => note(id).map(|n| spot(*s, n)),
            Some(Drag::Body { id, moved: true, .. }) => note(id).map(|n| pitch(n.lane())),
            Some(Drag::Edge { id, .. }) => note(id).map(|n| format!("{:.3} s", n.len as f64 / v.rate as f64)),
            Some(_) => None,
            None => match self.hit(r, v, q) {
                Some((n, On::Spot(s))) => Some(spot(s, n)),
                _ => None,
            },
        };
        let Some(text) = text else { return };
        let gal = g.layout_no_wrap(text, FontId::proportional(12.0), HEAD_LINE);
        let mut at = q + vec2(14.0, -30.0);
        at.x = at.x.min(r.right() - gal.size().x - 14.0);
        at.y = at.y.max(r.top() + 2.0);
        let b = Rect::from_min_size(at, gal.size() + vec2(12.0, 8.0));
        g.rect(b, 4.0, PANEL, Stroke::new(1.0f32, BAR_LINE), StrokeKind::Inside);
        g.galley(at + vec2(6.0, 4.0), gal, TEXT);
    }

    // ---- mouse and keys

    fn wheel(&mut self, u: &egui::Ui, r: Rect, v: &View, resp: &egui::Response) {
        let Some(q) = resp.hover_pos() else { return };
        let (d, z, m) = u.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers));
        if z != 1.0 {
            let t = self.t(r, q.x);
            self.spp /= z as f64;
            self.hold(r, v);
            self.t0 = t - (q.x - r.left() - KEYS) as f64 * self.spp;
        } else if d != egui::Vec2::ZERO && m.alt {
            let k = self.m(r, q.y);
            self.lane = (self.lane * 2f32.powf((d.x + d.y) / 240.0)).clamp(6.0, 40.0);
            self.top = k + ((q.y - r.top() - RULER) / self.lane) as f64;
        } else if d != egui::Vec2::ZERO {
            self.t0 -= d.x as f64 * self.spp;
            self.top += (d.y / self.lane) as f64;
        } else {
            return;
        }
        self.hold(r, v);
    }

    fn gestures(&mut self, u: &egui::Ui, r: Rect, s: &Shared, v: &View, resp: &egui::Response) {
        let (pressed, released, down, m, double, delta) = u.input(|i| {
            let p = &i.pointer;
            (p.primary_pressed(), p.primary_released(), p.primary_down(), i.modifiers, p.button_double_clicked(egui::PointerButton::Primary), p.delta())
        });
        let Some(q) = u.input(|i| i.pointer.latest_pos()) else { return };
        let on_board = resp.contains_pointer() && q.y >= r.top() + RULER && q.x >= r.left() + KEYS;
        if self.drag.is_none() && on_board {
            let icon = match (self.hit(r, v, q), self.tool) {
                _ if self.noise(r, v, q).is_some() => CursorIcon::ResizeVertical,
                (Some((_, On::Spot(_))), _) => CursorIcon::ResizeVertical,
                (_, Tool::Pencil | Tool::Scissors) => CursorIcon::Crosshair,
                (Some((_, On::Left | On::Right)), _) => CursorIcon::ResizeHorizontal,
                (Some(_), _) => CursorIcon::Grab,
                _ => CursorIcon::Default,
            };
            u.ctx().set_cursor_icon(icon);
        }
        let noise = self.noise(r, v, q).filter(|_| on_board).and_then(|i| v.noises.as_ref()?.get(i));
        if let (true, Some(z)) = (double, noise) {
            self.drag = None;
            s.send(Msg::End(false));
            return s.send(Msg::Edit(Command::Noise { kind: None, at: Some(z.start), by: 0.0, to: Some(0.0) }));
        }
        if double && on_board {
            if let Some((n, On::Note)) = self.hit(r, v, q) {
                if self.tool == Tool::Pointer {
                    self.drag = None;
                    s.send(Msg::End(false));
                    return s.send(Msg::Edit(Command::Original { ids: vec![n.id.clone()] }));
                }
            }
        }
        if pressed && resp.contains_pointer() && q.y < r.top() + RULER && q.x > r.left() + KEYS && !s.playing.load(Relaxed) {
            // on the ruler: listen from there
            s.hear_from.store(0, Relaxed);
            s.hear_to.store(v.frames as i64, Relaxed);
            return s.hear.store((self.t(r, q.x) as i64).clamp(0, v.frames as i64), Relaxed);
        }
        if let (true, Some(z)) = (pressed, noise) {
            self.drag = Some(Drag::Noise { at: z.start, sum: 0.0 });
        } else if pressed && on_board {
            self.press(r, s, v, q, m);
        } else if down && delta != egui::Vec2::ZERO {
            self.dragged(r, s, v, q, m, delta);
        }
        if released || (self.drag.is_some() && !down) {
            match self.drag.take() {
                Some(Drag::Draw { from }) => {
                    let (a, b) = (self.t(r, from.x) as i64, self.t(r, q.x) as i64);
                    let click = (from.x - q.x).abs() < 3.0;
                    s.send(Msg::Edit(Command::Draw { from: a.min(b), to: if click { a.min(b) } else { a.max(b) } }));
                }
                Some(Drag::Body { id, alone, moved, .. }) => {
                    if moved {
                        s.send(Msg::End(true));
                    } else if !alone {
                        self.sel = [id].into();
                    }
                }
                Some(Drag::Spot { .. } | Drag::Edge { .. } | Drag::Noise { .. }) => s.send(Msg::End(true)),
                _ => {}
            }
        }
    }
    fn press(&mut self, r: Rect, s: &Shared, v: &View, q: Pos2, m: egui::Modifiers) {
        let hit = self.hit(r, v, q);
        self.drag = match (hit, self.tool) {
            (Some((n, On::Spot(spot))), _) => Some(Drag::Spot { id: n.id.clone(), spot, sum: 0.0 }),
            (Some((n, _)), Tool::Scissors) => {
                s.send(Msg::Edit(Command::Split { id: n.id.clone(), at: self.t(r, q.x) as i64 }));
                None
            }
            (None, Tool::Pencil) => Some(Drag::Draw { from: q }),
            (None, _) => {
                let before = if m.shift { self.sel.clone() } else { BTreeSet::new() };
                self.sel = before.clone();
                Some(Drag::Band { from: q, before })
            }
            (Some((n, _)), _) if m.shift => {
                if !self.sel.remove(&n.id) {
                    self.sel.insert(n.id.clone());
                }
                None
            }
            (Some((n, on)), _) => {
                if !self.sel.contains(&n.id) {
                    self.sel = [n.id.clone()].into();
                }
                let id = n.id.clone();
                match on {
                    On::Left => Some(Drag::Edge { id, left: true, from: q, at: n.start }),
                    On::Right => Some(Drag::Edge { id, left: false, from: q, at: n.end() }),
                    _ => Some(Drag::Body { id, from: q, at: n.start, along_x: None, alone: self.sel.len() == 1, moved: false }),
                }
            }
        };
    }
    fn dragged(&mut self, r: Rect, s: &Shared, v: &View, q: Pos2, m: egui::Modifiers, delta: egui::Vec2) {
        let ids = self.ids();
        let free = m.ctrl && m.shift;
        let mut drag = self.drag.take();
        match &mut drag {
            Some(Drag::Band { from, before }) => {
                let b = Rect::from_two_pos(*from, q);
                let over = v.notes.iter().filter(|n| self.boxed(r, n).0.intersects(b)).map(|n| n.id.clone());
                self.sel = before.iter().cloned().chain(over).collect();
            }
            Some(Drag::Spot { spot, sum, .. }) => {
                let unit = if *spot == Spot::Gain || m.shift { 0.25 } else { 1.0 };
                *sum -= delta.y as f64 * unit;
                s.send(Msg::Preview(match spot {
                    Spot::Fine => Command::Fine { ids, by: *sum, to: None },
                    k => Command::Param { ids, name: k.param().into(), by: *sum, to: None },
                }));
            }
            Some(Drag::Noise { at, sum }) => {
                *sum -= delta.y as f64 * 0.25;
                s.send(Msg::Preview(Command::Noise { kind: None, at: Some(*at), by: *sum, to: None }));
            }
            Some(Drag::Edge { id, left, from, at }) => {
                let by = self.snap(v, *at as f64 + (q.x - from.x) as f64 * self.spp, free) - *at;
                s.send(Msg::Preview(Command::Resize { id: id.clone(), edge: if *left { "start" } else { "end" }.into(), by, around: false }));
            }
            Some(Drag::Body { from, at, along_x, moved, .. }) => {
                let d = q - *from;
                if *moved || d.length() >= 3.0 {
                    *moved = true;
                    let c = if *along_x.get_or_insert(d.x.abs() > d.y.abs()) {
                        Command::Move { ids, by: self.snap(v, *at as f64 + d.x as f64 * self.spp, free) - *at, around: false }
                    } else {
                        Command::Transpose { ids, by: (-d.y / self.lane).round() as i32, keep: m.alt }
                    };
                    s.send(Msg::Preview(c));
                }
            }
            _ => {}
        }
        self.drag = drag;
    }

    fn keys(&mut self, u: &egui::Ui, s: &Shared, v: &View) {
        let list = u.input(|i| i.events.clone());
        let space = |e: &egui::Event| matches!(e, egui::Event::Key { key: Key::Space, pressed: true, .. }) || matches!(e, egui::Event::Text(t) if t == " ");
        if list.iter().any(space) {
            self.space.press();
        }
        if v.state != State::Ready {
            return;
        }
        for e in list {
            let egui::Event::Key { key, pressed: true, modifiers: m, .. } = e else { continue };
            let ids = self.ids();
            let some = !ids.is_empty();
            match key {
                Key::Escape if self.drag.is_some() => {
                    self.drag = None;
                    s.send(Msg::End(false));
                }
                Key::Z if m.command => s.send(Msg::Undo(!m.shift)),
                Key::Y if m.command => s.send(Msg::Undo(false)),
                Key::A if m.command => self.sel = v.notes.iter().map(|n| n.id.clone()).collect(),
                Key::J if m.command && some => s.send(Msg::Edit(Command::Join { ids })),
                Key::ArrowUp | Key::ArrowDown if m.alt && some => {
                    s.send(Msg::Edit(Command::Transpose { ids, by: if key == Key::ArrowUp { 1 } else { -1 }, keep: false }))
                }
                Key::Delete | Key::Backspace if some => s.send(Msg::Edit(Command::Delete { ids })),
                _ => {}
            }
        }
    }
}
