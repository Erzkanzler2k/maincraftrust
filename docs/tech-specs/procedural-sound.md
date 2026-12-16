# Procedural Sound (SFX + Ambience + Music) — Technical Spec

## Context

MainCraftRust has no audio at all. The project rule is "no external assets": every texture,
font and icon is drawn in code at startup. Sound follows the same rule — every clip is
synthesized from scratch at runtime; no samples, no audio files shipped.

Source requirements come from the grill session (see Ambiguity Report at the bottom).

## Requirements (product summary)

- **SFX**: block break / place / mining hit / footstep, player hurt / death / eat / fall / splash,
  item pickup, tool break, UI click / open / close / craft / craft-fail, station open, furnace done,
  mobs (ambient, hurt, death, bow shot, arrow hit, spider hiss leap, creeper hiss, explosion).
- **Unique per block type**: every non-air block id (including plants, glass, ice, wool colours,
  ores, terracotta, wool, gold block, cave decor) has its own sound parameters for break, place,
  mining hit and (for solid blocks) footstep. The 8 water levels share the water family.
- **Ambience loops**: wind (outdoor), cave drone (underground), water (standing in / next to water).
- **Music**: calm generative ambient pads — day / night / menu / underground variants, crossfaded
  by game state. No melody-heavy chiptune, no stingers required.
- **Spatial**: world sounds attenuate with distance from the listener (max ~40 blocks) and pan
  stereo by the horizontal direction to the player's right vector. UI and music/ambience are not
  positional.
- **Settings**: pause-menu sliders MASTER / SFX / MUSIC (mouse drag, % readout), `M` toggles mute.
  Persisted in `settings.txt` next to the working directory (same place as `character.txt`):
  `master=0.80`, `sfx=0.85`, `music=0.60`, `muted=0`. Missing/corrupt file → defaults.
- **Robustness**: no audio device / stream failure → silent fallback, game behaves exactly as before.
  `MCR_SOUND=off` disables audio. `MCR_SOUND_DUMP=<file.wav>` renders a demo catalog (every block's
  break/place/footstep + every non-block SFX + a few seconds of each loop) as 44.1 kHz stereo
  16-bit WAV at startup for offline verification.
- **Verification**: unit tests (synthesis sanity, per-block uniqueness, mixer math, settings
  roundtrip, engine fallback), `cargo test`, `MCR_SOUND=off` smoke run, WAV dump inspection.

## Non-Goals

- No external audio assets, samplers or decoders; no `rodio`/`hound` dependencies.
- No voice/dialogue, no speech synthesis.
- No reverb, no HRTF/3D binaural, no occlusion raycasting, no doppler.
- No recording/input capture.
- No rain/thunder (no weather system exists).
- No per-mob footstep/step animation sounds; mob sounds are event/ambient cues only.

## Constraints

- One new dependency: `cpal` (cross-platform audio output: WASAPI / ALSA / CoreAudio). WAV
  writing is implemented by hand (~30 lines).
- Audio callback must never block on synthesis or file I/O: clips are synthesized on the main
  thread (or a background loop-gen thread) and sent as `Arc<Clip>` through an `mpsc` channel.
- Output sample rate is taken from the opened device stream; clips are synthesized at 44.1 kHz and
  linearly resampled in the mixer voice step so 48 kHz devices work.
- Existing 53 tests must stay green; `update_mobs`/`tick_furnaces`/`update_item_entities`/
  `update_arrows` signatures may change to return cue data, call sites updated.

## Decomposition

- **events** (`src/sound/events.rs`) — `Sfx` enum, `LoopKind`, `Volumes`, `AudioEnv` data types.
- **synth** (`src/sound/synth.rs`) — pure DSP primitives + WAV encoder (no I/O knowledge).
- **settings** (`src/sound/settings.rs`) — `SoundSettings`, load/save `settings.txt`.
- **bank** (`src/sound/bank.rs`) — maps `Sfx`/`LoopKind` → deterministic `Arc<Clip>`; per-block
  `BlockVoice` derivation; music/ambience loop synthesis.
- **mixer** (`src/sound/mixer.rs`) — pure stereo mixer: voice pool, spatial gain/pan, loop fades,
  volume groups, resampling, soft clip. Test seam for all mixing behavior.
- **engine** (`src/sound/engine.rs`) — studio facade: cpal stream lifecycle, command channel,
  background loop generation, env→track selection, settings, `MCR_SOUND*`, `dump_demo`.
- **integration** (`src/render.rs`, `src/mobs.rs`, `src/world.rs`, `src/items.rs`) — emits cues
  for gameplay events, pause sliders, `M` mute.
- **docs** (`README.md`) — audio section, controls, env vars, tests list; fix stale "Чего пока нет".

## Modules

### events

**Responsibility:** vocabulary of everything that can make sound, shared by callers, bank, mixer.

**Public interface:**
```rust
pub enum Sfx {
    BlockBreak(u8), BlockPlace(u8), Footstep(u8), MiningHit(u8),
    PlayerHurt, PlayerDeath, Eat, CraftFail, Pickup, ToolBreak, Splash, Swim, Land,
    UiClick, UiOpen, UiClose, Craft, OpenStation(u8), FurnaceDone,
    MobAmbient(MobKind), MobHurt(MobKind), MobDeath(MobKind),
    BowShoot, ArrowHit, CreeperHiss, Explosion,
}
pub enum LoopKind { Wind, Cave, Water, MusicMenu, MusicDay, MusicNight, MusicCave }
pub struct Volumes { pub master: f32, pub sfx: f32, pub music: f32, pub muted: bool }
pub struct AudioEnv {
    pub mode: Mode,          // Menu | Playing | Paused
    pub daylight: f32,
    pub listener_pos: Vec3,
    pub listener_right: Vec3,
    pub underground: bool,   // cave / below surface with low skylight
    pub near_water: bool,
    pub in_water: bool,
}
```

**Invariants:** all volume fields in `0.0..=1.0`; `Sfx` and `LoopKind` are `Copy + Eq`.

**Failure modes:** unknown mob/block ids are clamped by the bank (never panic).

**Tests:** enum coverage is compile-time; covered indirectly by bank tests.

### synth

**Responsibility:** deterministic sample-level building blocks and WAV encoding.

**Public interface:**
```rust
pub const SR: u32 = 44_100;
pub struct Rng(u64);
impl Rng { pub fn new(seed: u64) -> Self; pub fn f32(&mut self) -> f32; pub fn range(&mut self, lo: f32, hi: f32) -> f32; }

pub fn env_ad(t: f32, attack: f32, decay: f32) -> f32;          // 0→1→exp decay
pub fn sine(phase: f32) -> f32; pub fn saw(phase: f32) -> f32; pub fn square(phase: f32) -> f32;
pub fn lowpass(samples: &mut [f32], cutoff_hz: f32, sr: u32);
pub fn highpass(samples: &mut [f32], cutoff_hz: f32, sr: u32);
pub fn soft_limit(samples: &mut [f32], peak: f32);              // normalize to peak (no-op on silence)
pub fn wav_pcm16_stereo(samples: &[f32], sr: u32) -> Vec<u8>;   // interleaved stereo f32 -> WAV bytes
pub fn is_sane(samples: &[f32]) -> bool;                        // non-empty, all finite, peak <= 1.0
```

**Invariants:**
- All generators produce finite `f32` in `-1.0..=1.0`.
- `wav_pcm16_stereo` produces a valid RIFF/WAVE header: 16-bit PCM, 2 channels, given rate.
- Determinism: same seed + parameters → byte-identical output.

**Failure modes:** empty/silent input → `soft_limit` leaves zeros; `is_sane` rejects NaN.

**Tests:**
- `env_ad` starts near 0, peaks ≤ 1, decays monotonically after attack.
- `lowpass`/`highpass` reduce energy in the rejected band (white noise RMS check).
- `soft_limit` normalizes peak to requested value and never divides by zero on silence.
- `wav_pcm16_stereo` header fields at fixed offsets (RIFF size, WAVE, fmt, data, channels=2,
  bits=16, rate) and payload length = samples.len() * 2 bytes.
- `Rng` is deterministic and stays in `[0,1)`.

### settings

**Responsibility:** user volume preferences and their text persistence.

**Public interface:**
```rust
pub const SETTINGS_FILE: &str = "settings.txt";
impl SoundSettings {
    pub fn load(path: &str) -> SoundSettings;   // missing/corrupt/garbage -> defaults
    pub fn save(&self, path: &str);
    pub fn volumes(&self) -> Volumes;
    pub fn set(&mut self, which: VolumeChannel, v: f32); // clamps 0..=1
    pub fn toggle_mute(&mut self);
}
pub enum VolumeChannel { Master, Sfx, Music }
```

**Invariants:** clamps to `0..=1`; NaN → 0 (or default on load); save is a plain `write` that ignores IO errors.

**Failure modes:** unreadable file → defaults; out-of-range values clamped; unknown keys ignored.

**Tests:** defaults; roundtrip save→load equality; clamping of 2.0 / -1.0; garbage lines ignored;
missing file → defaults.

### bank

**Responsibility:** deterministic synthesis of every clip from `Sfx` / `LoopKind`, including a
unique voice per block id.

**Public interface:**
```rust
pub struct Clip { pub data: Arc<[f32]>, pub channels: u8, pub sample_rate: u32, pub looped: bool }
pub struct Bank { /* cache */ }
impl Bank {
    pub fn new() -> Self;
    pub fn sfx(&mut self, ev: Sfx) -> Arc<Clip>;     // cached, deterministic
    pub fn loop_clip(kind: LoopKind) -> Arc<Clip>;   // deterministic, stereo, seamless
}
```

**BlockVoice derivation (unique per block):**
```rust
struct BlockVoice {
    family: Family,   // Stone, Wood, Earth, Sand, Gravel, Snow, Leaves, Plant, Glass, Ice,
                      // Wool, Metal, Obsidian, Brick, Terracotta, Bookshelf, ...
    semitones: f32,   // family base pitch * 2^(semitones/12): ((id * 7) % 17) - 8
    decay: f32,       // seconds: family base * (1.0 + 0.11 * ((id * 5) % 13))
    rough: f32,       // 0..1 filter/noise-color variation from hash(id, name)
    grains: u32,      // 3..=8 short grains per break
}
```
Pair `(semitones, decay)` uses mod-17 and mod-13 cycles: unique for ids 0..221, so every pair of
block ids has distinct pitch/duration parameters. Family picks the timbre recipe (crack / knock /
crunch / rustle / tinkle / soft thud / metallic ring / gritty hiss / stone click).

Per action:
- `BlockBreak(id)`: ~0.25–0.45 s, `grains` noise/ring bursts with the voice's decay and pitch.
- `BlockPlace(id)`: one short thud/tick (~0.09–0.16 s), same voice, lower pitch.
- `MiningHit(id)`: very short tick (~0.05 s).
- `Footstep(id)`: soft ~0.07 s tap (plants rustle, glass/metal tick; solid blocks only for gameplay).
- Water family (13, 57..=64) → splash/swish family.
- Non-block `Sfx`: dedicated recipes (see events list). Mob voices depend on `MobKind`.
- Loops: stereo, 8–12 s, seamless via equal-length tail crossfade into head.

**Invariants:**
- Every clip is sane (`synth::is_sane`) and audible (RMS > 0 for SFX; loops RMS > 0).
- Same `Sfx` twice → equal samples; clips cached by key.
- Break/place/footstep clips differ pairwise across all non-air, non-liquid block ids
  (fingerprint distance test below).

**Failure modes:** out-of-range block id clamps to a default cube voice; unknown enum values
impossible by type.

**Tests:**
- Every `Sfx` for a sample of blocks/mobs yields a non-empty, finite, peak ≤ 1.0 clip with RMS > 0.001.
- **Per-block uniqueness**: for ids 1..=BLOCK_COUNT-1 excluding water levels, compute a
  fingerprint `[rms, zero_cross_rate, spectral_centroid_3band, duration_ms, attack_ms, pitch_proxy]`
  from the break clip; assert all fingerprints pairwise differ by > threshold, and clips are not
  byte-identical. Same test for place clips over solid blocks.
- Body segregation sanity: stone break fingerprint differs from wood, leaves, glass, wool.
- Loops: stereo, sane, deterministic; loop length in 8.0–12.0 s; tail crossfade continuity
  (last sample ≈ first sample, no click).

### mixer

**Responsibility:** pure mixing: voice playback, distance attenuation, stereo pan, loop crossfades,
volume groups, resampling, soft clipping.

**Public interface:**
```rust
pub struct Mixer { /* ... */ }
impl Mixer {
    pub fn new(sample_rate: u32) -> Self;
    pub fn set_volumes(&mut self, v: Volumes);
    pub fn set_listener(&mut self, pos: Vec3, right: Vec3);
    pub fn trigger(&mut self, clip: Arc<Clip>, pos: Option<Vec3>, gain: f32);
    pub fn set_loop(&mut self, kind: LoopKind, clip: Option<Arc<Clip>>, gain: f32); // gain 0 = fade out
    pub fn mix(&mut self, out: &mut [f32]);         // stereo interleaved, overwrite
    pub fn active_voices(&self) -> usize;
}
pub fn spatial_gains(pos: Vec3, listener: Vec3, right: Vec3) -> (f32, f32);
```

**Invariants:**
- Non-positional voice gains = (1, 1). Positional: `d = |pos - listener|`; attenuation
  `a = (1 - d/40)^2` clamped to `0..1`, zero beyond 40 blocks; pan `p = clamp((pos-listener)·right
  / max(d, 0.001), -1, 1)`; `left = a*(1 - 0.7*max(p,0))`, `right = a*(1 + 0.7*min(p,0))`.
  (Full pan to the right zeroes nothing entirely, ±30% level difference max 0.7 factor.)
  Simpler: `left = a * (0.5 - 0.5*p*0.8 + 0.5*...)` — implement as: `pan = p*0.8`; `left = a*(1 - pan.max(0.0))`, `right = a*(1 + pan.min(0.0))`.
- SFX voices scale with `master * sfx`; music loops with `master * music`; ambience loops
  (Wind/Cave/Water) with `master * sfx`; `muted` → all gains 0 but voices still advance.
- Pool capped at 24 simultaneous SFX voices; lowest-gain oldest voice is dropped on overflow.
- Loop target gains ramp linearly to target over 0.5 s (fade in/out); discontinued loops free
  themselves when gain reaches 0 (and no further `set_loop` target).
- Voices resample from `clip.sample_rate` to mixer rate with linear interpolation.
- Final sample clamped with soft clip (`tanh`-like) to `-1.0..=1.0`; output overwritten (not added).

**Failure modes:** empty clip → voice skipped; zero-length `out` → no-op; unbalanced stereo
lengths → treated as mono source.

**Tests:** spatial gains (center, left, right, far, behind); pan direction; attenuation zero >40;
volume groups (sfx vs music vs master vs muted); voice ends when clip finishes and disappears from
pool; looping voice keeps playing; fade out reaches 0 and frees; pool cap respected; resampling:
44.1k clip in 48k mixer completes in proportionally correct number of mixer samples; output stays
in `-1..=1` with many simultaneous voices; `mix` overwrites previous out content.

### engine

**Responsibility:** the one facade the game talks to: owns Bank, cpal stream + command sender,
settings, background loop generator, env-to-track selection, and the offline dump.

**Public interface:**
```rust
pub struct AudioEngine { /* ... */ }
impl AudioEngine {
    pub fn new() -> Self;                       // honors MCR_SOUND=off; starts loop-gen thread
    pub fn enabled(&self) -> bool;
    pub fn play(&mut self, ev: Sfx, pos: Option<Vec3>);
    pub fn update(&mut self, env: &AudioEnv);   // listener, loop selection, loop clips drain
    pub fn settings(&self) -> &SoundSettings;
    pub fn set_volume(&mut self, ch: VolumeChannel, v: f32);
    pub fn toggle_mute(&mut self) -> bool;      // returns muted
    pub fn save_settings(&self);
}
pub fn dump_demo(path: &str) -> std::io::Result<()>;  // stereo WAV catalog
```

**Invariants:**
- `AudioEngine::new()` never panics when no audio device exists; `enabled()` is false and
  `play`/`update` become cheap no-ops.
- Device sample rate is honored; a stereo f32 output config is preferred, falling back to any
  supported config on the default output device.
- `MCR_SOUND=off` → disabled, no device is opened.
- `MCR_SOUND_DUMP=<path>` (read in `AudioEngine::new` or renderer init) writes `dump_demo(path)`.
- Track selection by env: Menu → `MusicMenu`; Playing + underground → `MusicCave`;
  Playing + daylight < 0.35 → `MusicNight`; else `MusicDay`. Ambience: Wind when not underground;
  Cave when underground; Water when `near_water || in_water`. Paused → all loop targets × 0.35.

**Failure modes:** default output device missing / stream build error → log warn, disabled.
Channel send failure (stream died) → ignored.

**Tests:**
- `dump_demo` writes a WAV whose header parses and whose duration is ≥ 20 s; file size matches
  header; cleanup temp file.
- Engine with `MCR_SOUND=off` (set env inside test, restore after): `enabled() == false`,
  `play`/`update` don't panic.
- Settings accessors: `set_volume` clamps; `toggle_mute` flips and returns state.
- Note: real cpal device output is verified by the smoke/WAV-dump run, not unit tests (CI may
  have no sound card).

### integration (render / mobs / world / items)

**Responsibility:** emit the right cue at the right gameplay moment; pause UI sliders; `M` mute.

**Changes:**
- `mobs.rs`: `update_mobs` returns `MobTick { killed: Vec<(MobKind, Vec3)>, blasts: Vec<Vec3>,
  arrow_shots: Vec<Vec3>, hisses: Vec<Vec3> }`; `update_arrows` returns
  `Vec<ArrowCue { pos: Vec3, player: bool }>`.
- `world.rs`/`items.rs`: `FurnaceState::tick` returns `bool` (smelt completed);
  `World::tick_furnaces` returns `Vec<(i32, i32, i32)>` of completed furnace positions.
- `render.rs`:
  - `Renderer::new`: `audio: sound::AudioEngine`, `prev_health`, `foot_accum`, `prev_on_ground`,
    `prev_in_water`, `swim_accum`, `mob_ambient_timer`, `env_timer`, `pause_sliders`,
    `sound_drag: Option<VolumeChannel>`.
  - Footsteps from horizontal distance walked while grounded (every ~1.8 m, 1.3 m sprinting) on
    block `(pos.x, pos.y-0.2, pos.z)`; landing thud when becoming grounded after a fall; splash on
    entering water; swim swish while moving in water every ~0.9 s; player hurt from health drop;
    death cue before respawn.
  - `break_block` → `BlockBreak(id)`; place → `BlockPlace(sel)`; breaking loop → `MiningHit(id)`
    every 0.22 s; eat → `Eat` / `CraftFail`; attack → `MobHurt(kind)`; tool break when durability
    hits 0 (`damage_held_tool` returns bool); opening chest/table/furnace → `OpenStation(id)`;
    inventory open/close, slot clicks, successful craft, UI buttons → `UiClick`/`UiOpen`/`Craft`;
    `MobTick` blasts → `Explosion`, arrows → `BowShoot`/`ArrowHit`, hisses → `CreeperHiss`,
    killed mobs → `MobDeath`; `FurnaceDone`; `Pickup` from `update_item_entities` count.
  - Random `MobAmbient(kind)` every 4–8 s for a mob within 20 blocks.
  - `AudioEnv` built each frame; `audio.update(&env)`; `audio.save_settings()` when slider changed.
  - Pause menu: three sliders (MASTER / SFX / MUSIC) drawn with track/knob/% and drag handling in
    `on_mouse_button` + `on_cursor_moved`; `M` toggles mute + toast.
- All sounds are called only while `playing`/menus as appropriate; nothing plays during pure
  loading except menu music.

**Tests:** compile + existing 53 tests green (updated call sites) + new sound tests + smoke runs:
`MCR_SOUND=off MCR_SMOKE_SECS=8`, `MCR_SOUND_DUMP=/tmp/mcr_sound.wav MCR_SMOKE_SECS=3`, and a
default-audio smoke run if the environment has an audio device.

## Sequence

1. **events + settings + synth** (foundation — pure types, no audio device).
2. **bank** (foundation — clips; proves per-block uniqueness with tests).
3. **mixer** (foundation — pure DSP mixing; spatial + loop fades).
4. **engine + dump_demo + Renderer hook for MCR_SOUND/DUMP** (tracer bullet: engine exists,
   disabled fallback proven, WAV catalog written and inspectable).
   ← END OF TRACER BULLET: audible catalog dump + silent fallback without touching gameplay.
5. **integration cues** (render/mobs/world/items wiring, footsteps, mobs, furnace, pickups).
6. **pause UI sliders + M mute + settings.txt** (player-facing controls).
7. **README update + push to GitHub** (document audio, fix stale "Чего пока нет", cross-platform
   run note, new env vars/tests).

## Open Questions

- Exact cpal version API (0.18): confirm builder signature at implementation time; pin in Cargo.toml.
- Perceptual quality of synthesized music can only be judged by listening to the dump; tests
  guarantee sanity/continuity, not taste. If the dump sounds harsh, tune recipes without changing
  interfaces.

## Ambiguity Report

```
Ambiguity Report:
  Goals:        0.25  ✓ clear
  Acceptance:   0.25  ✓ clear
  Boundaries:   0.25  ✓ clear
  Alternatives: 0.25  ✓ clear
  Assumptions:  0.25  ✓ clear
  ──────────────────────────────
  Aggregate:    0.25  ✓ below threshold (0.4 freeform; spec gate kept permissive by explicit
                      user confirmation of scope in grill questions 1-5)
```
