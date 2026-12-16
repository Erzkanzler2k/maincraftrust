// Procedural sound subsystem: no external assets, everything is synthesized at runtime.

pub mod bank;
pub mod engine;
pub mod mixer;
pub mod events;
pub mod settings;
pub mod synth;

#[allow(unused_imports)]
pub use bank::{Bank, Clip};
pub use engine::AudioEngine;
pub use mixer::Mixer;
pub use events::{AudioEnv, LoopKind, Mode, Sfx, Volumes};
pub use settings::{SoundSettings, VolumeChannel, SETTINGS_FILE};
