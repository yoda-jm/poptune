//! PopTune as a VST3 effect: an insert on a track that keeps the voice as it passes, shows its notes in its own window
//! and plays them back corrected, at the same place of the host's timeline.

pub mod engine;
mod space;
mod window;

use engine::{Grid, Host, Player, Saved, Shared, Worker};
use nih_plug::params::persist::PersistentField;
use nih_plug::prelude::*;
use nih_plug_egui::EguiState;
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::thread::JoinHandle;

pub struct PopTune {
    params: Arc<Settings>,
    player: Player,
    worker: Option<Worker>,
    thread: Option<JoinHandle<()>>,
    stop: Arc<AtomicBool>,
    rate: u32,
}

/// The corrections, in the host's session.
struct Store(Arc<Shared>);
impl<'a> PersistentField<'a, Saved> for Store {
    fn set(&self, v: Saved) {
        self.0.restore(v);
    }
    fn map<F: Fn(&Saved) -> R, R>(&self, f: F) -> R {
        f(&self.0.saved.lock().unwrap())
    }
}

#[derive(Params)]
pub struct Settings {
    #[persist = "window"]
    window: Arc<EguiState>,
    #[persist = "corrections"]
    store: Store,
    /// Not a control: its changes tell the host that the session is to be saved.
    #[id = "edits"]
    edits: IntParam,
}

impl Default for PopTune {
    fn default() -> Self {
        let (shared, player, worker) = engine::make(engine::captures());
        PopTune {
            params: Arc::new(Settings {
                window: EguiState::from_size(1100, 620),
                store: Store(shared),
                edits: IntParam::new("Edits", 0, IntRange::Linear { min: 0, max: 9999 }).non_automatable().hide(),
            }),
            player,
            worker: Some(worker),
            thread: None,
            stop: Default::default(),
            rate: 0,
        }
    }
}
impl Drop for PopTune {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

const fn io(n: u32) -> AudioIOLayout {
    AudioIOLayout { main_input_channels: NonZeroU32::new(n), main_output_channels: NonZeroU32::new(n), ..AudioIOLayout::const_default() }
}

impl Plugin for PopTune {
    const NAME: &'static str = "PopTune";
    const VENDOR: &'static str = "PopTune";
    const URL: &'static str = "https://github.com/yoda-jm/poptune";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[io(1), io(2)];
    type SysExMessage = ();
    type BackgroundTask = ();

    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }
    fn editor(&mut self, _: AsyncExecutor<Self>) -> Option<Box<dyn Editor>> {
        window::open(self.params.clone())
    }
    fn initialize(&mut self, _: &AudioIOLayout, config: &BufferConfig, _: &mut impl InitContext<Self>) -> bool {
        self.rate = config.sample_rate as u32;
        if let Some(w) = self.worker.take() {
            self.thread = Some(w.spawn(self.stop.clone()));
        }
        true
    }
    fn process(&mut self, buffer: &mut Buffer, _: &mut AuxiliaryBuffers, context: &mut impl ProcessContext<Self>) -> ProcessStatus {
        let t = context.transport();
        let pos = t.pos_samples();
        let grid = match (t.tempo, pos, t.pos_beats()) {
            (Some(bpm), Some(p), Some(b)) if bpm > 0.0 => Some(Grid {
                bpm,
                meter: [t.time_sig_numerator.unwrap_or(4).max(1) as u32, t.time_sig_denominator.unwrap_or(4).max(1) as u32],
                zero: p - (b * 60.0 / bpm * self.rate as f64).round() as i64,
            }),
            _ => None,
        };
        let host = Host { playing: t.playing && pos.is_some(), pos: pos.unwrap_or(0), rate: self.rate, grid };
        self.player.process(buffer.as_slice(), host);
        ProcessStatus::KeepAlive
    }
}

impl Vst3Plugin for PopTune {
    const VST3_CLASS_ID: [u8; 16] = *b"PopTuneNoteEdit1";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] = &[Vst3SubCategory::Fx, Vst3SubCategory::PitchShift];
}
nih_export_vst3!(PopTune);
