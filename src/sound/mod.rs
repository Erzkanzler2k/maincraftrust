// Procedural sound subsystem: no external assets, everything is synthesized at runtime.

pub mod events;
pub mod settings;
pub mod synth;

pub use events::{AudioEnv, LoopKind, Mode, Sfx, Volumes};
pub use settings::{SoundSettings, VolumeChannel, SETTINGS_FILE};
