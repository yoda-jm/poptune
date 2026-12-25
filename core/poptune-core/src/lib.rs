//! PopTune core: note detection, the note model, the pitch-curve maths and the renderer.
//!
//! Memory in, memory out: no file, no clock, no thread, no randomness, no global state (docs/spec.md 2.1).
//! Transcendental functions come from `libm`, so native and wasm builds give the same bytes.

pub mod command;
pub mod curve;
pub mod detect;
pub mod dsp;
pub mod midi;
pub mod model;
pub mod noise;
pub mod propose;
pub mod psola;
pub mod retime;
pub mod segment;
pub mod session;
pub mod sound;
pub mod synth;
pub mod timemap;
pub mod world;

pub use detect::analyse;
pub use model::{Analysis, Frame, Noise, Note, Project, Track};
pub use session::Session;
