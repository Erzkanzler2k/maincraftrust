// Audio engine: the single facade the game talks to. Owns the clip bank, settings, cpal
// output stream (when available), background loop generation and the offline WAV dump.

use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

use glam::Vec3;

use super::bank::{Bank, Clip};
use super::events::{AudioEnv, LoopKind, Mode, Sfx};
use super::mixer::Mixer;
use super::settings::{SoundSettings, VolumeChannel, SETTINGS_FILE};
use super::synth::{self, SR};
use crate::block::{self, BLOCK_COUNT};
use crate::mobs::MobKind;

enum Cmd {
    Trigger(Arc<Clip>, Option<Vec3>, f32),
    SetLoop(LoopKind, Option<Arc<Clip>>, f32),
    SetVolumes(super::events::Volumes),
    SetListener(Vec3, Vec3),
}

/// `MCR_SOUND=off` (also 0/false/mute) disables audio entirely.
pub fn sound_disabled_by_env(v: Option<&str>) -> bool {
    match v {
        Some(s) => matches!(s.trim().to_ascii_lowercase().as_str(), "off" | "0" | "false" | "mute"),
        None => false,
    }
}

/// Which loops (and at what target gain) the given game state asks for.
pub fn desired_loop_gains(env: &AudioEnv) -> [f32; 8] {
    let mut g = [0.0f32; 8];
    let scale = match env.mode {
        Mode::Menu => 1.0,
        Mode::Playing => 1.0,
        Mode::Paused => 0.35,
    };
    if env.mode == Mode::Menu {
        g[LoopKind::MusicMenu.index()] = 0.55;
        g[LoopKind::Wind.index()] = 0.28;
    } else {
        let music = if env.underground {
            (LoopKind::MusicCave, 0.6)
        } else if env.daylight < 0.35 {
            (LoopKind::MusicNight, 0.55)
        } else {
            (LoopKind::MusicDay, 0.5)
        };
        g[music.0.index()] = music.1;
        if env.underground {
            g[LoopKind::Cave.index()] = 0.5;
        } else {
            g[LoopKind::Wind.index()] = 0.38;
        }
        if env.near_water || env.in_water {
            g[LoopKind::Water.index()] = 0.45;
        }
        if env.precip > 0.05 && !env.underground {
            g[LoopKind::Rain.index()] = 0.5 * env.precip.clamp(0.0, 1.0);
        }
    }
    for x in g.iter_mut() {
        *x *= scale;
    }
    g
}

fn event_gain(ev: Sfx) -> f32 {
    match ev {
        Sfx::Footstep(_) => 0.5,
        Sfx::MiningHit(_) => 0.42,
        Sfx::UiClick => 0.55,
        Sfx::MobAmbient(_) => 0.55,
        Sfx::BlockPlace(_) => 0.75,
        Sfx::Swim => 0.5,
        _ => 0.9,
    }
}

pub struct AudioEngine {
    stream: Option<Box<dyn cpal::traits::StreamTrait>>,
    tx: Option<Sender<Cmd>>,
    bank: Bank,
    settings: SoundSettings,
    settings_path: String,
    loop_rx: Option<Receiver<(LoopKind, Arc<Clip>)>>,
    loops: HashMap<LoopKind, Arc<Clip>>,
    sent_gain: [f32; 8],
    sent_have: [bool; 8],
}

impl AudioEngine {
    pub fn new() -> Self {
        Self::create(true, SETTINGS_FILE.to_string())
    }

    fn create(allow_device: bool, settings_path: String) -> Self {
        let settings = SoundSettings::load(&settings_path);
        if allow_device {
            if let Ok(path) = std::env::var("MCR_SOUND_DUMP") {
                if !path.is_empty() {
                    match dump_demo(&path) {
                        Ok(()) => log::info!("sound catalog dumped to {path}"),
                        Err(e) => log::warn!("MCR_SOUND_DUMP failed: {e}"),
                    }
                }
            }
        }
        let mut eng = Self {
            stream: None,
            tx: None,
            bank: Bank::new(),
            settings,
            settings_path,
            loop_rx: None,
            loops: HashMap::new(),
            sent_gain: [0.0; 8],
            sent_have: [false; 8],
        };
        let off = sound_disabled_by_env(std::env::var("MCR_SOUND").ok().as_deref());
        if allow_device && !off {
            match open_stream(eng.settings.volumes()) {
                Ok((stream, tx, loop_rx)) => {
                    eng.stream = Some(stream);
                    eng.tx = Some(tx);
                    eng.loop_rx = Some(loop_rx);
                }
                Err(e) => {
                    log::warn!("audio disabled: {e}");
                }
            }
        }
        eng
    }

    #[cfg(test)]
    fn headless(settings_path: &str) -> Self {
        Self::create(false, settings_path.to_string())
    }

    pub fn enabled(&self) -> bool {
        self.tx.is_some()
    }

    pub fn play(&mut self, ev: Sfx, pos: Option<Vec3>) {
        let Some(tx) = &self.tx else { return };
        let clip = self.bank.sfx(ev);
        let _ = tx.send(Cmd::Trigger(clip, pos, event_gain(ev)));
    }

    pub fn update(&mut self, env: &AudioEnv) {
        // collect freshly synthesized loop clips from the background thread
        let mut fresh: Vec<(LoopKind, Arc<Clip>)> = Vec::new();
        if let Some(rx) = &self.loop_rx {
            while let Ok((k, c)) = rx.try_recv() {
                fresh.push((k, c));
            }
        }
        for (k, c) in fresh {
            self.loops.insert(k, c);
            let i = k.index();
            self.sent_have[i] = false;
            self.sent_gain[i] = 0.0;
        }
        let Some(tx) = &self.tx else { return };
        let _ = tx.send(Cmd::SetListener(env.listener_pos, env.listener_right));
        let desired = desired_loop_gains(env);
        for (i, kind) in LoopKind::ALL.iter().enumerate() {
            let g = desired[i];
            let changed = (g - self.sent_gain[i]).abs() > 0.005;
            let need_start = g > 0.0 && !self.sent_have[i];
            let need_stop = g <= 0.0 && (self.sent_have[i] || self.sent_gain[i] > 0.0);
            if !(changed || need_start || need_stop) {
                continue;
            }
            if g > 0.0 {
                if let Some(clip) = self.loops.get(kind).cloned() {
                    let _ = tx.send(Cmd::SetLoop(*kind, Some(clip), g));
                    self.sent_have[i] = true;
                    self.sent_gain[i] = g;
                } else {
                    // clip not synthesized yet: mark as not sent so it starts once ready
                    self.sent_have[i] = false;
                    self.sent_gain[i] = 0.0;
                }
            } else {
                let _ = tx.send(Cmd::SetLoop(*kind, None, 0.0));
                self.sent_have[i] = false;
                self.sent_gain[i] = 0.0;
            }
        }
    }

    pub fn settings(&self) -> &SoundSettings {
        &self.settings
    }

    pub fn set_volume(&mut self, ch: VolumeChannel, v: f32) {
        self.settings.set(ch, v);
        if let Some(tx) = &self.tx {
            let _ = tx.send(Cmd::SetVolumes(self.settings.volumes()));
        }
    }

    pub fn toggle_mute(&mut self) -> bool {
        self.settings.toggle_mute();
        if let Some(tx) = &self.tx {
            let _ = tx.send(Cmd::SetVolumes(self.settings.volumes()));
        }
        self.settings.muted
    }

    pub fn save_settings(&self) {
        self.settings.save(&self.settings_path);
    }

    pub fn set_graphics(&mut self, msaa: u32, rd: i32) {
        self.settings.set_graphics(msaa, rd);
    }

    pub fn with_settings(&mut self, f: impl FnOnce(&mut crate::sound::SoundSettings)) {
        f(&mut self.settings);
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

fn open_stream(
    volumes: super::events::Volumes,
) -> Result<(Box<dyn cpal::traits::StreamTrait>, Sender<Cmd>, Receiver<(LoopKind, Arc<Clip>)>), String> {
    use cpal::traits::{DeviceTrait, HostTrait};
    use cpal::SampleFormat;

    let host = cpal::default_host();
    let device = host.default_output_device().ok_or_else(|| "no output device".to_string())?;
    let supported = device.default_output_config().map_err(|e| format!("no default output config: {e}"))?;
    let sample_format = supported.sample_format();
    let config = supported.config();
    let channels = config.channels as usize;

    let (tx, rx) = mpsc::channel::<Cmd>();
    let (loop_tx, loop_rx) = mpsc::channel::<(LoopKind, Arc<Clip>)>();
    // heavy loop synthesis happens off the main thread; clips arrive through the channel
    std::thread::spawn(move || {
        for kind in LoopKind::ALL {
            if loop_tx.send((kind, Bank::loop_clip(kind))).is_err() {
                break;
            }
        }
    });

    let mut mixer = Mixer::new(config.sample_rate);
    mixer.set_volumes(volumes);

    let stream: Box<dyn cpal::traits::StreamTrait> = match sample_format {
        SampleFormat::F32 => Box::new(build_stream::<f32>(&device, config, mixer, rx, channels)?),
        SampleFormat::I16 => Box::new(build_stream::<i16>(&device, config, mixer, rx, channels)?),
        SampleFormat::I32 => Box::new(build_stream::<i32>(&device, config, mixer, rx, channels)?),
        SampleFormat::I8 => Box::new(build_stream::<i8>(&device, config, mixer, rx, channels)?),
        SampleFormat::U8 => Box::new(build_stream::<u8>(&device, config, mixer, rx, channels)?),
        SampleFormat::U16 => Box::new(build_stream::<u16>(&device, config, mixer, rx, channels)?),
        SampleFormat::U32 => Box::new(build_stream::<u32>(&device, config, mixer, rx, channels)?),
        SampleFormat::F64 => Box::new(build_stream::<f64>(&device, config, mixer, rx, channels)?),
        other => return Err(format!("unsupported sample format {other:?}")),
    };
    log::info!("audio stream opened: {} Hz, {} ch, {:?}", config.sample_rate, channels, sample_format);
    Ok((stream, tx, loop_rx))
}

fn apply_cmd(mixer: &mut Mixer, cmd: Cmd) {
    match cmd {
        Cmd::Trigger(clip, pos, gain) => mixer.trigger(clip, pos, gain),
        Cmd::SetLoop(kind, clip, gain) => mixer.set_loop(kind, clip, gain),
        Cmd::SetVolumes(v) => mixer.set_volumes(v),
        Cmd::SetListener(pos, right) => mixer.set_listener(pos, right),
    }
}

fn build_stream<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut mixer: Mixer,
    rx: Receiver<Cmd>,
    channels: usize,
) -> Result<<cpal::Device as cpal::traits::DeviceTrait>::Stream, String>
where
    T: cpal::SizedSample + cpal::FromSample<f32>,
{
    use cpal::traits::{DeviceTrait, StreamTrait};
    let channels = channels.max(1);
    let mut scratch: Vec<f32> = Vec::new();
    let stream = device
        .build_output_stream::<T, _, _>(
            config,
            move |data: &mut [T], _info| {
                while let Ok(cmd) = rx.try_recv() {
                    apply_cmd(&mut mixer, cmd);
                }
                let frames = data.len() / channels;
                scratch.resize(frames * 2, 0.0);
                mixer.mix(&mut scratch);
                for f in 0..frames {
                    let l = scratch[f * 2];
                    let r = scratch[f * 2 + 1];
                    let base = f * channels;
                    if channels == 1 {
                        data[base] = T::from_sample((l + r) * 0.5);
                    } else {
                        data[base] = T::from_sample(l);
                        data[base + 1] = T::from_sample(r);
                        for c in 2..channels {
                            data[base + c] = T::from_sample(0.0);
                        }
                    }
                }
            },
            |e| log::warn!("audio stream error: {e}"),
            None,
        )
        .map_err(|e| format!("failed to build output stream: {e}"))?;
    stream.play().map_err(|e| format!("failed to start output stream: {e}"))?;
    Ok(stream)
}

fn push_stereo(out: &mut Vec<f32>, data: &[f32]) {
    for &s in data {
        out.push(s);
        out.push(s);
    }
}

fn silence(out: &mut Vec<f32>, secs: f32) {
    let n = (secs * SR as f32) as usize;
    out.extend(std::iter::repeat(0.0f32).take(n * 2));
}

/// Render a demo catalog WAV: every block type's break/place/footstep, every non-block event,
/// and a short slice of every loop. Stereo 44.1 kHz 16-bit PCM.
pub fn dump_demo(path: &str) -> std::io::Result<()> {
    let mut bank = Bank::new();
    let mut out: Vec<f32> = Vec::new();
    for id in 1..BLOCK_COUNT as u8 {
        push_stereo(&mut out, &bank.sfx(Sfx::BlockBreak(id)).data);
        silence(&mut out, 0.05);
        push_stereo(&mut out, &bank.sfx(Sfx::BlockPlace(id)).data);
        silence(&mut out, 0.05);
        if block::is_solid(id) && !block::is_liquid(id) {
            push_stereo(&mut out, &bank.sfx(Sfx::Footstep(id)).data);
            silence(&mut out, 0.05);
        }
        silence(&mut out, 0.10);
    }
    let mut events = vec![
        Sfx::PlayerHurt,
        Sfx::PlayerDeath,
        Sfx::Eat,
        Sfx::CraftFail,
        Sfx::Pickup,
        Sfx::ToolBreak,
        Sfx::Splash,
        Sfx::Swim,
        Sfx::Land,
        Sfx::UiClick,
        Sfx::UiOpen,
        Sfx::UiClose,
        Sfx::Craft,
        Sfx::OpenStation(block::CHEST),
        Sfx::OpenStation(block::FURNACE),
        Sfx::OpenStation(block::CRAFTING_TABLE),
        Sfx::FurnaceDone,
        Sfx::BowShoot,
        Sfx::ArrowHit,
        Sfx::CreeperHiss,
        Sfx::Explosion,
        Sfx::VillagerAmbient,
        Sfx::VillagerHurt,
        Sfx::VillagerDeath,
        Sfx::LavaSizzle,
        Sfx::FireCrackle,
        Sfx::Thunder,
    ];
    for k in [
        MobKind::Pig,
        MobKind::Sheep,
        MobKind::Cow,
        MobKind::Zombie,
        MobKind::Skeleton,
        MobKind::Spider,
        MobKind::Creeper,
        MobKind::Bat,
    ] {
        events.push(Sfx::MobAmbient(k));
        events.push(Sfx::MobHurt(k));
        events.push(Sfx::MobDeath(k));
    }
    for ev in events {
        push_stereo(&mut out, &bank.sfx(ev).data);
        silence(&mut out, 0.12);
    }
    for kind in LoopKind::ALL {
        let c = Bank::loop_clip(kind);
        let n = ((2.5 * SR as f32) as usize * 2).min(c.data.len());
        out.extend_from_slice(&c.data[..n]);
        silence(&mut out, 0.2);
    }
    let bytes = synth::wav_pcm16_stereo(&out, SR);
    std::fs::write(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_disable_parsing() {
        assert!(sound_disabled_by_env(Some("off")));
        assert!(sound_disabled_by_env(Some(" OFF ")));
        assert!(sound_disabled_by_env(Some("0")));
        assert!(sound_disabled_by_env(Some("false")));
        assert!(!sound_disabled_by_env(Some("on")));
        assert!(!sound_disabled_by_env(None));
    }

    #[test]
    fn desired_loops_follow_mode_time_and_place() {
        let mut env = AudioEnv::default();
        env.mode = Mode::Menu;
        let g = desired_loop_gains(&env);
        assert!(g[LoopKind::MusicMenu.index()] > g[LoopKind::MusicDay.index()]);
        assert!(g[LoopKind::Wind.index()] > 0.0);
        assert_eq!(g[LoopKind::MusicDay.index()], 0.0);

        env.mode = Mode::Playing;
        env.daylight = 1.0;
        let day = desired_loop_gains(&env);
        assert!(day[LoopKind::MusicDay.index()] > 0.0);
        assert_eq!(day[LoopKind::MusicNight.index()], 0.0);
        assert_eq!(day[LoopKind::MusicCave.index()], 0.0);
        assert!(day[LoopKind::Wind.index()] > 0.0);
        assert_eq!(day[LoopKind::Water.index()], 0.0);

        env.daylight = 0.1;
        let night = desired_loop_gains(&env);
        assert!(night[LoopKind::MusicNight.index()] > 0.0);
        assert_eq!(night[LoopKind::MusicDay.index()], 0.0);

        env.underground = true;
        env.near_water = true;
        let cave = desired_loop_gains(&env);
        assert!(cave[LoopKind::MusicCave.index()] > 0.0);
        assert_eq!(cave[LoopKind::MusicDay.index()], 0.0);
        assert_eq!(cave[LoopKind::MusicNight.index()], 0.0);
        assert_eq!(cave[LoopKind::Wind.index()], 0.0);
        assert!(cave[LoopKind::Cave.index()] > 0.0);
        assert!(cave[LoopKind::Water.index()] > 0.0);

        env.mode = Mode::Paused;
        let paused = desired_loop_gains(&env);
        assert!((paused[LoopKind::MusicCave.index()] - cave[LoopKind::MusicCave.index()] * 0.35).abs() < 1e-5);

        // rain bed follows precipitation on the surface (not underground, scaled when paused)
        env.mode = Mode::Playing;
        env.underground = false;
        env.precip = 0.0;
        assert_eq!(desired_loop_gains(&env)[LoopKind::Rain.index()], 0.0);
        env.precip = 1.0;
        let rainy = desired_loop_gains(&env);
        assert!(rainy[LoopKind::Rain.index()] > 0.3, "rain loop should play at full precipitation");
        env.underground = true;
        assert_eq!(desired_loop_gains(&env)[LoopKind::Rain.index()], 0.0, "no rain sound underground");
    }

    #[test]
    fn dump_demo_writes_a_valid_long_wav() {
        let path = std::env::temp_dir().join(format!("mcr_sound_dump_test_{}.wav", std::process::id()));
        let p = path.to_str().unwrap();
        dump_demo(p).expect("dump should succeed");
        let bytes = std::fs::read(&path).expect("dump file exists");
        assert!(bytes.len() > 44 + 44100 * 4 * 20, "demo should be >= 20 s of stereo audio, got {} bytes", bytes.len());
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(&bytes[36..40], b"data");
        let data_len = u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]);
        assert_eq!(data_len as usize, bytes.len() - 44);
        assert_eq!(u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]), SR);
        assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 2);
        // not silent
        let peak = bytes[44..].iter().fold(0u8, |m, &b| m.max(b));
        assert!(peak > 8);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn headless_engine_is_safe_and_persists_settings() {
        let path = std::env::temp_dir().join(format!("mcr_engine_test_{}.txt", std::process::id()));
        let p = path.to_str().unwrap();
        let _ = std::fs::remove_file(&path);
        let mut eng = AudioEngine::headless(p);
        assert!(!eng.enabled());
        // no device: everything must be a cheap no-op
        eng.play(Sfx::UiClick, None);
        eng.play(Sfx::BlockBreak(block::STONE), Some(Vec3::new(1.0, 2.0, 3.0)));
        let mut env = AudioEnv::default();
        env.mode = Mode::Playing;
        env.daylight = 1.0;
        eng.update(&env);
        // settings accessors clamp and persist
        eng.set_volume(VolumeChannel::Master, 5.0);
        assert_eq!(eng.settings().master, 1.0);
        eng.set_volume(VolumeChannel::Master, -2.0);
        assert_eq!(eng.settings().master, 0.0);
        eng.set_volume(VolumeChannel::Master, 0.75);
        eng.set_volume(VolumeChannel::Music, 0.4);
        let muted = eng.toggle_mute();
        assert!(muted);
        assert!(eng.settings().muted);
        eng.save_settings();
        let loaded = SoundSettings::load(p);
        assert!((loaded.master - 0.75).abs() < 0.01);
        assert!((loaded.music - 0.4).abs() < 0.01);
        assert!(loaded.muted);
        let unmuted = eng.toggle_mute();
        assert!(!unmuted);
        let _ = std::fs::remove_file(&path);
    }
}
