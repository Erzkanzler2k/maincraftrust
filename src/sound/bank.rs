// Clip bank: deterministic synthesis of every one-shot sound and every looping bed.
// No samples, no files — every block type gets its own derived voice.

use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::Arc;

use super::events::{LoopKind, Sfx};
use super::synth::{self, Rng, SR};
use crate::block::{self, *};
use crate::mobs::MobKind;

#[derive(Clone, Debug)]
pub struct Clip {
    pub data: Arc<[f32]>,
    pub channels: u8,
    pub sample_rate: u32,
    pub looped: bool,
}

pub struct Bank {
    cache: HashMap<Sfx, Arc<Clip>>,
}

impl Bank {
    pub fn new() -> Self {
        Self { cache: HashMap::new() }
    }

    pub fn sfx(&mut self, ev: Sfx) -> Arc<Clip> {
        if let Some(c) = self.cache.get(&ev) {
            return c.clone();
        }
        let clip = Arc::new(render_sfx(ev));
        self.cache.insert(ev, clip.clone());
        clip
    }

    pub fn loop_clip(kind: LoopKind) -> Arc<Clip> {
        Arc::new(synth_loop(kind))
    }
}

impl Default for Bank {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Block voices
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Family {
    Stone,
    Wood,
    Earth,
    Sand,
    Gravel,
    Snow,
    Leaves,
    Plant,
    Glass,
    Ice,
    Wool,
    Metal,
    Obsidian,
    Brick,
    Terracotta,
    Bookshelf,
    Liquid,
}

#[derive(Clone, Copy)]
struct BlockVoice {
    family: Family,
    /// pitch multiplier around 1.0 (17 unique offsets, unique per id mod 17)
    pitch: f32,
    /// decay/duration multiplier (13 unique offsets, unique per id mod 13)
    decay_scale: f32,
    /// 0..1 noise colour variation
    rough: f32,
    /// 0.7..1.3 timbre brightness (noise filter / overtone colour), unique per id mod 11
    bright: f32,
    /// 0..1 second-partial weight, unique per id mod 7
    harm: f32,
    /// bursts per break clip: 3..=7
    grains: u32,
    seed: u64,
}

fn hash_name(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn family_of(id: u8) -> Family {
    match id {
        GRASS | DIRT | PODZOL | FARMLAND | SAVANNA_GRASS | CAVE_MOSS | MYCELIUM => Family::Earth,
        STONE | COBBLE | STONE_BRICKS | COAL_ORE | IRON_ORE | GOLD_ORE | DIAMOND_ORE | SPAWNER
        | MOSSY_COBBLE | SANDSTONE | BEDROCK => Family::Stone,
        END_STONE | SAND | RED_SAND => Family::Sand,
        GRAVEL => Family::Gravel,
        SNOW => Family::Snow,
        OAK_LOG | BIRCH_LOG | CHERRY_LOG | JUNGLE_LOG | AUTUMN_LOG | OAK_PLANKS | CRAFTING_TABLE | FURNACE
        | CHEST | QUEST_BOARD => Family::Wood,
        BOOKSHELF => Family::Bookshelf,
        OAK_LEAVES | BIRCH_LEAVES | CHERRY_LEAVES | JUNGLE_LEAVES | ACACIA_LEAVES | AUTUMN_LEAVES => Family::Leaves,
        TALL_GRASS | POPPY | DANDELION | CACTUS | DEAD_BUSH | DRY_GRASS | FERN | STALAGMITE
        | STALACTITE | GLOW_MUSHROOM | CAVE_MUSHROOM | KELP | SEAGRASS | BLUE_FLOWER | WHITE_FLOWER | TORCH => Family::Plant,
        GLASS | END_PORTAL => Family::Glass,
        ICE => Family::Ice,
        WOOL_WHITE..=WOOL_BLACK => Family::Wool,
        GOLD_BLOCK | ANVIL | COPPER_BLOCK | BRONZE_BLOCK => Family::Metal,
        OXIDIZED_COPPER | STEEL_BLOCK | MARBLE | POLISHED_MARBLE | SLATE | POLISHED_SLATE => Family::Stone,
        CRYSTAL_BLOCK | GLOW_CRYSTAL | DARK_GLASS => Family::Glass,
        OBSIDIAN => Family::Obsidian,
        BRICKS => Family::Brick,
        TERRA_WHITE..=TERRA_BROWN => Family::Terracotta,
        WATER | FLOW1..=FALLING_WATER => Family::Liquid,
        _ => Family::Stone,
    }
}

fn block_voice(id: u8) -> BlockVoice {
    let family = family_of(id);
    // Bijective modular cycles: (semitone, decay, bright, harm) is unique across the registry.
    // Variations are deliberately narrow (±3 semitones) so every block keeps its material lane:
    // leaves never climb into the glass range, wool never turns bright, etc.
    let semis = ((id as i32 * 3) % 7 - 3) as f32;
    let pitch = 2.0f32.powf(semis / 12.0);
    let decay_scale = 1.0 + 0.11 * ((id as u32 * 5) % 13) as f32;
    let bright = 0.88 + 0.06 * ((id as u32 * 2) % 5) as f32;
    let harm = ((id as u32 * 3) % 5) as f32 / 4.0;
    let name = block::def(id).name;
    let seed = hash_name(name).wrapping_mul(0x9E3779B97F4A7C15) ^ (id as u64).wrapping_mul(0xD6E8FEB86659FD93) ^ 0xA5A5_5A5A_1234_5678;
    let mut rng = Rng::new(seed);
    let rough = rng.f32();
    let grains = 3 + (rng.next_u32() % 5);
    BlockVoice { family, pitch, decay_scale, rough, bright, harm, grains, seed }
}

struct Recipe {
    base_hz: f32,
    tone: f32,
    noise: f32,
    noise_lp: f32,
    noise_hp: f32,
    decay: f32,
    grain: f32,
    /// cascade order of the noise low-pass (6 dB/oct per pole)
    poles: u32,
    /// envelope attack of each burst in seconds (longer = softer, fewer clicks)
    attack: f32,
}

fn recipe(f: Family) -> Recipe {
    match f {
        Family::Stone => Recipe { base_hz: 235.0, tone: 0.55, noise: 0.9, noise_lp: 1100.0, noise_hp: 200.0, decay: 0.085, grain: 0.42, poles: 2, attack: 0.002 },
        Family::Wood => Recipe { base_hz: 165.0, tone: 0.75, noise: 0.7, noise_lp: 800.0, noise_hp: 80.0, decay: 0.11, grain: 0.5, poles: 2, attack: 0.002 },
        Family::Earth => Recipe { base_hz: 85.0, tone: 0.35, noise: 1.0, noise_lp: 500.0, noise_hp: 0.0, decay: 0.07, grain: 0.45, poles: 3, attack: 0.005 },
        Family::Sand => Recipe { base_hz: 0.0, tone: 0.0, noise: 1.0, noise_lp: 1400.0, noise_hp: 200.0, decay: 0.11, grain: 0.55, poles: 3, attack: 0.006 },
        Family::Gravel => Recipe { base_hz: 0.0, tone: 0.0, noise: 1.0, noise_lp: 1100.0, noise_hp: 120.0, decay: 0.08, grain: 0.35, poles: 3, attack: 0.004 },
        Family::Snow => Recipe { base_hz: 0.0, tone: 0.0, noise: 1.0, noise_lp: 600.0, noise_hp: 0.0, decay: 0.10, grain: 0.5, poles: 3, attack: 0.006 },
        Family::Leaves => Recipe { base_hz: 0.0, tone: 0.0, noise: 1.0, noise_lp: 1400.0, noise_hp: 250.0, decay: 0.13, grain: 0.35, poles: 3, attack: 0.006 },
        Family::Plant => Recipe { base_hz: 0.0, tone: 0.0, noise: 1.0, noise_lp: 1500.0, noise_hp: 400.0, decay: 0.06, grain: 0.5, poles: 3, attack: 0.004 },
        Family::Glass => Recipe { base_hz: 3200.0, tone: 0.95, noise: 0.6, noise_lp: 3800.0, noise_hp: 2000.0, decay: 0.16, grain: 0.3, poles: 2, attack: 0.001 },
        Family::Ice => Recipe { base_hz: 1500.0, tone: 0.7, noise: 0.7, noise_lp: 2200.0, noise_hp: 900.0, decay: 0.13, grain: 0.35, poles: 2, attack: 0.0015 },
        Family::Wool => Recipe { base_hz: 0.0, tone: 0.0, noise: 1.0, noise_lp: 320.0, noise_hp: 0.0, decay: 0.06, grain: 0.5, poles: 3, attack: 0.005 },
        Family::Metal => Recipe { base_hz: 620.0, tone: 1.0, noise: 0.3, noise_lp: 2800.0, noise_hp: 1000.0, decay: 0.30, grain: 0.4, poles: 2, attack: 0.0015 },
        Family::Obsidian => Recipe { base_hz: 185.0, tone: 0.65, noise: 0.8, noise_lp: 950.0, noise_hp: 100.0, decay: 0.12, grain: 0.4, poles: 2, attack: 0.002 },
        Family::Brick => Recipe { base_hz: 300.0, tone: 0.5, noise: 0.9, noise_lp: 1100.0, noise_hp: 250.0, decay: 0.085, grain: 0.4, poles: 2, attack: 0.002 },
        Family::Terracotta => Recipe { base_hz: 260.0, tone: 0.55, noise: 0.8, noise_lp: 1000.0, noise_hp: 180.0, decay: 0.08, grain: 0.4, poles: 2, attack: 0.002 },
        Family::Bookshelf => Recipe { base_hz: 140.0, tone: 0.55, noise: 0.8, noise_lp: 800.0, noise_hp: 100.0, decay: 0.10, grain: 0.45, poles: 2, attack: 0.002 },
        Family::Liquid => Recipe { base_hz: 0.0, tone: 0.0, noise: 1.0, noise_lp: 1000.0, noise_hp: 150.0, decay: 0.15, grain: 0.7, poles: 3, attack: 0.006 },
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BlockAction {
    Break,
    Place,
    Footstep,
    MiningHit,
}

fn add_at(out: &mut [f32], start: usize, src: &[f32], gain: f32) {
    for (i, &s) in src.iter().enumerate() {
        let idx = start + i;
        if idx >= out.len() {
            break;
        }
        out[idx] += s * gain;
    }
}

fn fade_out(buf: &mut [f32], secs: f32) {
    let n = buf.len();
    let k = ((secs * SR as f32) as usize).min(n);
    if k == 0 {
        return;
    }
    for i in 0..k {
        let t = (i as f32 / k as f32).clamp(0.0, 1.0);
        let idx = n - k + i;
        buf[idx] *= 1.0 - t;
    }
}

fn render_block(id: u8, action: BlockAction) -> Vec<f32> {
    let v = block_voice(id);
    let f = recipe(v.family);
    let (dur, level) = match action {
        BlockAction::Break => (0.30 * v.decay_scale, 0.9),
        BlockAction::Place => (0.13 * v.decay_scale.sqrt(), 0.8),
        BlockAction::Footstep => (0.085 * v.decay_scale.sqrt(), 0.55),
        BlockAction::MiningHit => (0.06, 0.55),
    };
    let tag = match action {
        BlockAction::Break => 0x11u64,
        BlockAction::Place => 0x22u64,
        BlockAction::Footstep => 0x33u64,
        BlockAction::MiningHit => 0x44u64,
    };
    match v.family {
        Family::Leaves | Family::Plant => render_rustle(&v, action, dur, level, tag),
        Family::Wood | Family::Bookshelf => render_wood(&v, action, dur, level, tag),
        Family::Stone | Family::Brick | Family::Terracotta | Family::Obsidian => render_stone(&v, action, dur, level, tag),
        Family::Metal => render_metal(&v, action, dur, level, tag),
        _ => render_generic(&f, &v, action, dur, level, tag),
    }
}

/// Soft airy foliage rustle: a few smooth filtered-noise swells, no tonal ping.
fn render_rustle(v: &BlockVoice, action: BlockAction, dur: f32, level: f32, tag: u64) -> Vec<f32> {
    let n = ((dur * SR as f32).ceil() as usize).max(64);
    let mut out = vec![0.0f32; n];
    let mut rng = Rng::new(v.seed ^ tag.wrapping_mul(0x9E3779B97F4A7C15));
    let swells = match action {
        BlockAction::Break => if v.grains >= 5 { 3 } else { 2 },
        BlockAction::Footstep => 2,
        _ => 1,
    };
    for s in 0..swells {
        let t0 = if swells > 1 { rng.range(0.0, dur * 0.3) } else { 0.0 };
        let len = ((dur - t0) * rng.range(0.6, 0.95)).max(0.04);
        let bn = ((len * SR as f32) as usize).max(64);
        let mut nz: Vec<f32> = (0..bn).map(|_| rng.range(-1.0, 1.0)).collect();
        let lp = (1700.0 * v.pitch * v.bright * rng.range(0.85, 1.15)).clamp(1150.0, 2250.0);
        synth::lowpass(&mut nz, lp, SR);
        synth::lowpass(&mut nz, lp * 1.2, SR);
        synth::lowpass(&mut nz, lp * 1.35, SR);
        synth::lowpass(&mut nz, lp * 1.45, SR);
        synth::lowpass(&mut nz, lp * 1.55, SR);
        let hp = 230.0 + 150.0 * v.rough;
        synth::highpass(&mut nz, hp, SR);
        synth::highpass(&mut nz, hp * 0.8, SR);
        let attack = 0.012 + 0.01 * rng.f32();
        let decay = len * (0.4 + 0.14 * v.rough);
        let flutter_hz = 15.0 + 12.0 * rng.f32();
        let phase = rng.f32() * TAU;
        let g = (1.0 - 0.28 * s as f32 / swells as f32) * level;
        for (i, x) in nz.iter_mut().enumerate() {
            let t = i as f32 / SR as f32;
            let flutter = 0.82 + 0.18 * (TAU * flutter_hz * t + phase).sin();
            *x *= synth::env_ad(t, attack, decay) * flutter * g * 0.85;
        }
        fade_out(&mut nz, 0.012);
        let start = (t0 * SR as f32) as usize;
        add_at(&mut out, start, &nz, 1.0);
    }
    fade_out(&mut out, 0.01);
    synth::soft_limit(&mut out, 0.55);
    out
}

/// Woody knock: short damped inharmonic wood modes plus a muted crackle of noise.
fn render_wood(v: &BlockVoice, action: BlockAction, dur: f32, level: f32, tag: u64) -> Vec<f32> {
    let n = ((dur * SR as f32).ceil() as usize).max(64);
    let mut out = vec![0.0f32; n];
    let mut rng = Rng::new(v.seed ^ tag.wrapping_mul(0x9E3779B97F4A7C15));
    let bursts = match action {
        BlockAction::Break => 2 + (v.grains % 2),
        _ => 1,
    };
    let ratios = [1.0f32, 2.36, 3.91];
    let amps = [1.0f32, 0.3, 0.09];
    let decs = [0.068f32, 0.042, 0.024];
    for b in 0..bursts {
        let t0 = if bursts > 1 { rng.range(0.0, dur * 0.36) } else { 0.0 };
        let blen = (dur - t0).max(0.04);
        let bn = ((blen * SR as f32) as usize).max(64);
        let mut buf = vec![0.0f32; bn];
        let freq = 142.0 * v.pitch * rng.range(0.93, 1.07);
        let dscale = v.decay_scale * (0.7 + 0.3 * (b + 1) as f32 / bursts as f32);
        for m in 0..3 {
            let f0 = freq * ratios[m] * rng.range(0.99, 1.01);
            let ph = rng.f32() * TAU;
            let dec = (decs[m] * dscale).max(0.01);
            for (i, x) in buf.iter_mut().enumerate() {
                let t = i as f32 / SR as f32;
                *x += synth::sine(f0 * t + ph) * synth::env_ad(t, 0.0022, dec) * amps[m];
            }
        }
        // muted noise crackle (low-passed so it reads as fibrous wood, not static)
        let mut nz: Vec<f32> = (0..bn).map(|_| rng.range(-1.0, 1.0)).collect();
        let lp = (760.0 * v.pitch * v.bright * rng.range(0.88, 1.12)).clamp(380.0, 1500.0);
        synth::lowpass(&mut nz, lp, SR);
        synth::lowpass(&mut nz, lp * 1.3, SR);
        synth::highpass(&mut nz, 95.0, SR);
        let g_amp = (1.0 - 0.35 * b as f32 / bursts as f32) * level;
        for (i, x) in buf.iter_mut().enumerate() {
            let t = i as f32 / SR as f32;
            *x = *x * g_amp * 0.55 + nz[i] * synth::env_ad(t, 0.0028, 0.032 + 0.02 * v.rough) * g_amp * 0.55;
        }
        fade_out(&mut buf, 0.006);
        add_at(&mut out, (t0 * SR as f32) as usize, &buf, 1.0);
    }
    fade_out(&mut out, 0.006);
    synth::soft_limit(&mut out, 0.72);
    out
}

/// Rocky thud/tock: several short grains of low inharmonic modes plus a gritty crunch.
fn render_stone(v: &BlockVoice, action: BlockAction, dur: f32, level: f32, tag: u64) -> Vec<f32> {
    let n = ((dur * SR as f32).ceil() as usize).max(64);
    let mut out = vec![0.0f32; n];
    let mut rng = Rng::new(v.seed ^ tag.wrapping_mul(0x9E3779B97F4A7C15));
    let bursts = match action {
        BlockAction::Break => v.grains.min(5),
        _ => 1,
    };
    let ratios = [1.0f32, 1.74, 2.58];
    let amps = [1.0f32, 0.34, 0.12];
    let decs = [0.052f32, 0.028, 0.016];
    for b in 0..bursts {
        let t0 = if bursts > 1 { rng.range(0.0, dur * 0.42) } else { 0.0 };
        let blen = (dur - t0).max(0.035);
        let bn = ((blen * SR as f32) as usize).max(48);
        let mut buf = vec![0.0f32; bn];
        let freq = 152.0 * v.pitch * rng.range(0.9, 1.1);
        let dscale = v.decay_scale * rng.range(0.85, 1.15);
        for m in 0..3 {
            let f0 = freq * ratios[m] * rng.range(0.98, 1.02);
            let ph = rng.f32() * TAU;
            let dec = (decs[m] * dscale).max(0.008);
            for (i, x) in buf.iter_mut().enumerate() {
                let t = i as f32 / SR as f32;
                *x += synth::sine(f0 * t + ph) * synth::env_ad(t, 0.0018, dec) * amps[m];
            }
        }
        let mut nz: Vec<f32> = (0..bn).map(|_| rng.range(-1.0, 1.0)).collect();
        let lp = (1080.0 * v.pitch * v.bright * rng.range(0.85, 1.15)).clamp(450.0, 1800.0);
        synth::lowpass(&mut nz, lp, SR);
        synth::lowpass(&mut nz, lp * 1.35, SR);
        synth::highpass(&mut nz, 105.0, SR);
        let g_amp = (1.0 - 0.5 * b as f32 / bursts.max(1) as f32) * level;
        for (i, x) in buf.iter_mut().enumerate() {
            let t = i as f32 / SR as f32;
            let crunch_decay = 0.022 + 0.02 * v.rough;
            *x = *x * g_amp * 0.45 + nz[i] * synth::env_ad(t, 0.0016, crunch_decay) * g_amp * 0.7;
        }
        fade_out(&mut buf, 0.004);
        add_at(&mut out, (t0 * SR as f32) as usize, &buf, 1.0);
    }
    fade_out(&mut out, 0.004);
    synth::soft_limit(&mut out, 0.78);
    out
}

/// Metallic clank: inharmonic partials with slight beating, soft body thump and a short
/// brushed transient (no pure sine "ding").
fn render_metal(v: &BlockVoice, action: BlockAction, dur: f32, level: f32, tag: u64) -> Vec<f32> {
    let n = ((dur * SR as f32).ceil() as usize).max(64);
    let mut out = vec![0.0f32; n];
    let mut rng = Rng::new(v.seed ^ tag.wrapping_mul(0x9E3779B97F4A7C15));
    let mut add_clank = |start_s: f32, gain: f32, out: &mut Vec<f32>, rng: &mut Rng| {
        let blen = (dur - start_s).max(0.04);
        let bn = ((blen * SR as f32) as usize).max(64);
        let mut buf = vec![0.0f32; bn];
        let freq = 560.0 * v.pitch * rng.range(0.96, 1.04);
        let ratios = [1.0f32, 1.58, 2.23, 2.94];
        let amps = [1.0f32, 0.4, 0.19, 0.075];
        let decs = [0.23f32, 0.145, 0.085, 0.05];
        let dscale = v.decay_scale * 0.8;
        for m in 0..4 {
            let f0 = freq * ratios[m] * rng.range(0.995, 1.005);
            let f1 = f0 * 1.0065;
            let ph = rng.f32() * TAU;
            let dec = (decs[m] * dscale).max(0.015);
            for (i, x) in buf.iter_mut().enumerate() {
                let t = i as f32 / SR as f32;
                let env = synth::env_ad(t, 0.0016, dec);
                *x += (synth::sine(f0 * t + ph) + 0.55 * synth::sine(f1 * t + ph * 1.7)) * env * amps[m];
            }
        }
        // low body and short brushed transient, both low-passed
        for (i, x) in buf.iter_mut().enumerate() {
            let t = i as f32 / SR as f32;
            *x += synth::sine(freq * 0.47 * t) * synth::env_ad(t, 0.002, 0.05) * 0.35;
            *x *= gain * 0.42;
        }
        let mut nz: Vec<f32> = (0..bn).map(|_| rng.range(-1.0, 1.0)).collect();
        let lp = (2300.0 * v.bright * (0.9 + 0.2 * v.rough)).clamp(900.0, 3000.0);
        synth::lowpass(&mut nz, lp, SR);
        synth::lowpass(&mut nz, lp * 1.35, SR);
        synth::highpass(&mut nz, 380.0, SR);
        for (i, x) in buf.iter_mut().enumerate() {
            let t = i as f32 / SR as f32;
            *x += nz[i] * synth::env_ad(t, 0.0012, 0.022 + 0.014 * v.rough) * gain * 0.4;
        }
        fade_out(&mut buf, 0.008);
        add_at(out, (start_s * SR as f32) as usize, &buf, 1.0);
    };
    match action {
        BlockAction::Break => {
            add_clank(0.0, level, &mut out, &mut rng);
            add_clank(rng.range(0.025, 0.05), level * 0.6, &mut out, &mut rng);
        }
        _ => add_clank(0.0, level, &mut out, &mut rng),
    }
    fade_out(&mut out, 0.008);
    synth::soft_limit(&mut out, 0.7);
    out
}

/// Fallback procedural recipe for earth/sand/gravel/snow/glass/ice/wool/liquid families.
fn render_generic(f: &Recipe, v: &BlockVoice, action: BlockAction, dur: f32, level: f32, tag: u64) -> Vec<f32> {
    let n = ((dur * SR as f32).ceil() as usize).max(64);
    let mut out = vec![0.0f32; n];
    let mut rng = Rng::new(v.seed ^ tag.wrapping_mul(0x9E3779B97F4A7C15));
    let bursts = match action {
        BlockAction::Break => v.grains,
        _ => 1,
    };
    let burst_len = match action {
        BlockAction::Break => dur * f.grain,
        _ => dur,
    };
    let max_start = match action {
        BlockAction::Break => dur * 0.45,
        _ => 0.0,
    };
    for b in 0..bursts {
        let t0 = if bursts > 1 { rng.range(0.0, max_start) } else { 0.0 };
        let blen = (burst_len * rng.range(0.7, 1.25)).min(dur - t0).max(0.02);
        let bn = ((blen * SR as f32) as usize).max(32);
        let g_amp = if bursts > 1 { 1.0 - 0.5 * (b as f32 / bursts as f32) } else { 1.0 };
        let start = (t0 * SR as f32) as usize;
        let lp = f.noise_lp * v.pitch * v.bright * (0.85 + 0.3 * v.rough);
        let mut nz: Vec<f32> = (0..bn).map(|_| rng.range(-1.0, 1.0)).collect();
        for _ in 0..f.poles {
            synth::lowpass(&mut nz, lp, SR);
        }
        if f.noise_hp > 0.0 {
            let hp = f.noise_hp * (0.9 + 0.2 * v.rough);
            synth::highpass(&mut nz, hp, SR);
            synth::highpass(&mut nz, hp, SR);
        }
        let nz_decay = blen * 0.35;
        let nz_gain = f.noise * g_amp * level * 0.65;
        for i in 0..bn {
            let t = i as f32 / SR as f32;
            nz[i] *= synth::env_ad(t, f.attack, nz_decay) * nz_gain;
        }
        fade_out(&mut nz, 0.004);
        add_at(&mut out, start, &nz, 1.0);
        if f.tone > 0.0 {
            let freq = f.base_hz * v.pitch * rng.range(0.97, 1.03);
            let t_decay = f.decay * v.decay_scale * 0.6;
            let mut tn = vec![0.0f32; bn];
            for (i, s) in tn.iter_mut().enumerate() {
                let t = i as f32 / SR as f32;
                let w = synth::sine(freq * t) * 0.7
                    + synth::sine(freq * (2.0 - 0.3 * v.harm) * t) * (0.1 + 0.25 * v.harm)
                    + synth::sine(freq * (3.0 + 0.7 * v.harm) * t) * (0.08 + 0.15 * (1.0 - v.harm));
                *s = w * synth::env_ad(t, 0.0015, t_decay) * f.tone * g_amp * level * 0.55;
            }
            add_at(&mut out, start, &tn, 1.0);
        }
    }
    fade_out(&mut out, 0.004);
    synth::soft_limit(&mut out, 0.82);
    out
}

// ---------------------------------------------------------------------------
// One-shot recipes
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Wave {
    Sine,
    Saw,
    Square,
}

fn osc(w: Wave, phase: f32) -> f32 {
    match w {
        Wave::Sine => synth::sine(phase),
        Wave::Saw => synth::saw(phase),
        Wave::Square => synth::square(phase),
    }
}

fn tone(freq: f32, dur: f32, w: Wave, attack: f32, decay: f32, amp: f32) -> Vec<f32> {
    let n = ((dur * SR as f32).ceil() as usize).max(1);
    (0..n)
        .map(|i| {
            let t = i as f32 / SR as f32;
            osc(w, freq * t) * synth::env_ad(t, attack, decay) * amp
        })
        .collect()
}

fn sweep(f0: f32, f1: f32, dur: f32, w: Wave, attack: f32, decay: f32, amp: f32, vib_hz: f32, vib_amt: f32) -> Vec<f32> {
    let n = ((dur * SR as f32).ceil() as usize).max(1);
    let mut phase = 0.0f32;
    (0..n)
        .map(|i| {
            let t = i as f32 / SR as f32;
            let k = t / dur.max(1e-4);
            let mut f = f0 + (f1 - f0) * k;
            if vib_amt != 0.0 {
                f *= 1.0 + vib_amt * (TAU * vib_hz * t).sin();
            }
            phase += f / SR as f32;
            osc(w, phase) * synth::env_ad(t, attack, decay) * amp
        })
        .collect()
}

fn noise(dur: f32, lp: f32, hp: f32, attack: f32, decay: f32, amp: f32, rng: &mut Rng) -> Vec<f32> {
    let n = ((dur * SR as f32).ceil() as usize).max(1);
    let mut v: Vec<f32> = (0..n).map(|_| rng.range(-1.0, 1.0)).collect();
    if lp > 0.0 {
        synth::lowpass(&mut v, lp, SR);
        synth::lowpass(&mut v, lp * 1.5, SR);
    }
    if hp > 0.0 {
        synth::highpass(&mut v, hp, SR);
    }
    for (i, s) in v.iter_mut().enumerate() {
        let t = i as f32 / SR as f32;
        *s *= synth::env_ad(t, attack, decay) * amp;
    }
    v
}

fn finish(samples: Vec<f32>, peak: f32) -> Vec<f32> {
    let mut out = samples;
    fade_out(&mut out, 0.005);
    synth::soft_limit(&mut out, peak);
    out
}

fn mix_all(parts: &[(f32, Vec<f32>)], total: f32, peak: f32) -> Vec<f32> {
    let mut out = vec![0.0f32; ((total * SR as f32) as usize).max(1)];
    for (start, buf) in parts {
        let idx = (*start * SR as f32) as usize;
        add_at(&mut out, idx, buf, 1.0);
    }
    finish(out, peak)
}

/// Softer animal call: triangle/sine body with a little filtered saw, slight random jitter,
/// breathy noise and a mellow low-pass (avoids buzzy cartoon sweeps).
#[allow(clippy::too_many_arguments)]
fn animal_call(
    f0: f32,
    f1: f32,
    dur: f32,
    attack: f32,
    decay: f32,
    vib_hz: f32,
    vib_amt: f32,
    lp: f32,
    breath: f32,
    rng: &mut Rng,
) -> (Vec<f32>, f32) {
    let n = ((dur * SR as f32).ceil() as usize).max(1);
    let mut phase = 0.0f32;
    let mut jitter = 0.0f32;
    let mut v = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / SR as f32;
        let k = (t / dur).clamp(0.0, 1.0);
        if i % 96 == 0 {
            jitter = rng.range(-0.018, 0.018);
        }
        let mut f = f0 + (f1 - f0) * k;
        if vib_amt != 0.0 {
            f *= 1.0 + vib_amt * (TAU * vib_hz * t).sin();
        }
        f *= 1.0 + jitter;
        phase += f / SR as f32;
        let p = phase - phase.floor();
        let tri = 1.0 - 4.0 * (p - 0.5).abs();
        let body = tri * 0.5 + synth::sine(phase) * 0.4 + synth::saw(phase) * 0.06;
        v.push(body * synth::env_ad(t, attack, decay));
    }
    if breath > 0.0 {
        let mut nz = noise(dur, (lp * 0.8).max(220.0), 150.0, attack, decay.min(0.22), 0.45, rng);
        for (i, s) in v.iter_mut().enumerate() {
            if i < nz.len() {
                *s += nz[i] * breath;
            }
        }
    }
    if lp > 0.0 {
        synth::lowpass(&mut v, lp, SR);
        synth::lowpass(&mut v, lp * 1.35, SR);
    }
    (v, dur)
}

fn mob_voice(kind: MobKind, text: &str, rng: &mut Rng) -> (Vec<f32>, f32) {
    // returns (samples, nominal duration)
    match kind {
        MobKind::Pig => match text {
            "ambient" => {
                let (a, da) = animal_call(168.0, 132.0, 0.14, 0.014, 0.055, 12.0, 0.035, 760.0, 0.35, rng);
                let (b, db) = animal_call(148.0, 116.0, 0.17, 0.016, 0.065, 9.0, 0.035, 700.0, 0.32, rng);
                let total = da * 0.82 + db;
                let out = mix_all(&[(0.0, a), (da * 0.82, b)], total, 0.55);
                (out, total)
            }
            "hurt" => animal_call(205.0, 148.0, 0.2, 0.008, 0.065, 15.0, 0.04, 900.0, 0.4, rng),
            _ => animal_call(182.0, 92.0, 0.42, 0.012, 0.14, 8.0, 0.035, 780.0, 0.36, rng),
        },
        MobKind::Sheep => {
            let (f0, f1, dur, attack, decay) = match text {
                "ambient" => (215.0, 185.0, 0.52, 0.04, 0.22),
                "hurt" => (265.0, 220.0, 0.28, 0.015, 0.1),
                _ => (225.0, 130.0, 0.5, 0.025, 0.2),
            };
            animal_call(f0, f1, dur, attack, decay, 5.5, 0.05, 1050.0, 0.22, rng)
        }
        MobKind::Cow => {
            let (f0, f1, dur, attack, decay) = match text {
                "ambient" => (118.0, 92.0, 0.68, 0.07, 0.28),
                "hurt" => (152.0, 112.0, 0.34, 0.03, 0.12),
                _ => (124.0, 68.0, 0.66, 0.04, 0.25),
            };
            animal_call(f0, f1, dur, attack, decay, 2.6, 0.02, 460.0, 0.24, rng)
        }
        MobKind::Zombie => {
            let (f0, f1, dur, attack, decay) = match text {
                "ambient" => (86.0, 68.0, 0.62, 0.06, 0.26),
                "hurt" => (112.0, 82.0, 0.3, 0.03, 0.1),
                _ => (98.0, 46.0, 0.68, 0.04, 0.26),
            };
            let (mut v, dur) = animal_call(f0, f1, dur, attack, decay, 4.0, 0.02, 520.0, 0.65, rng);
            let growl = noise(dur, 480.0, 110.0, attack, decay, 0.35, rng);
            for (i, n) in growl.iter().enumerate() {
                if i < v.len() {
                    v[i] += n;
                }
            }
            (v, dur)
        }
        MobKind::Skeleton => {
            let dur = if text == "ambient" { 0.42 } else { 0.28 };
            let mut parts: Vec<(f32, Vec<f32>)> = Vec::new();
            let clicks = if text == "ambient" { 5 } else { 3 };
            for c in 0..clicks {
                let at = c as f32 * (dur / clicks as f32) * rng.range(0.75, 1.1);
                let mut nz = noise(0.05, 3000.0, 700.0, 0.0015, 0.018, 0.75, rng);
                synth::soft_limit(&mut nz, 0.75);
                parts.push((at, nz));
            }
            // hollow bone resonance
            let res = sweep(190.0, 155.0, 0.16, Wave::Sine, 0.01, 0.06, 0.25, 0.0, 0.0);
            parts.push((0.01, res));
            let out = mix_all(&parts, dur, 0.55);
            (out, dur)
        }
        MobKind::Spider => {
            let (dur, amp) = match text {
                "ambient" => (0.36, 0.42),
                "hurt" => (0.24, 0.65),
                _ => (0.44, 0.55),
            };
            let mut v = noise(dur, 4600.0, 1400.0, 0.025, dur * 0.45, amp, rng);
            synth::soft_limit(&mut v, 0.62);
            (v, dur)
        }
        MobKind::Creeper => {
            let (dur, amp, dec) = match text {
                "ambient" => (0.34, 0.34, 0.16),
                "hurt" => (0.26, 0.55, 0.11),
                _ => (0.42, 0.48, 0.2),
            };
            let mut v = noise(dur, 5200.0, 1500.0, 0.02, dec, amp, rng);
            synth::soft_limit(&mut v, 0.62);
            (v, dur)
        }
        MobKind::Bat => {
            let mut parts = Vec::new();
            let count = if text == "ambient" { 3 } else { 2 };
            for c in 0..count {
                let f = rng.range(2300.0, 2900.0);
                let mut s = sweep(f, f * 0.78, 0.045, Wave::Sine, 0.004, 0.018, 0.55, 0.0, 0.0);
                let mut nz = noise(0.03, 5000.0, 1500.0, 0.001, 0.012, 0.25, rng);
                synth::soft_limit(&mut nz, 0.4);
                for (i, n) in nz.iter().enumerate() {
                    if i < s.len() {
                        s[i] += n;
                    }
                }
                parts.push((c as f32 * 0.09, s));
            }
            let total = count as f32 * 0.09 + 0.06;
            let out = mix_all(&parts, total, 0.5);
            (out, total)
        }
        MobKind::Piglin => {
            let (f0, f1, dur, attack, decay) = match text {
                "ambient" => (126.0, 102.0, 0.32, 0.025, 0.14),
                "hurt" => (162.0, 124.0, 0.22, 0.012, 0.08),
                _ => (132.0, 70.0, 0.42, 0.02, 0.16),
            };
            animal_call(f0, f1, dur, attack, decay, 6.0, 0.03, 620.0, 0.42, rng)
        }
        MobKind::WitherSkeleton => {
            let dur = if text == "ambient" { 0.38 } else { 0.26 };
            let mut parts: Vec<(f32, Vec<f32>)> = Vec::new();
            for c in 0..3 {
                let at = c as f32 * (dur / 3.0) * rng.range(0.8, 1.1);
                let mut nz = noise(0.055, 2200.0, 650.0, 0.002, 0.02, 0.7, rng);
                synth::soft_limit(&mut nz, 0.68);
                parts.push((at, nz));
            }
            let air = noise(dur, 700.0, 160.0, 0.04, dur * 0.4, 0.35, rng);
            parts.push((0.0, air));
            let out = mix_all(&parts, dur, 0.56);
            (out, dur)
        }
        MobKind::Wolf => {
            let (f0, f1, dur, attack, decay) = match text {
                "ambient" => (255.0, 180.0, 0.16, 0.008, 0.055),
                "hurt" => (310.0, 230.0, 0.15, 0.006, 0.05),
                _ => (270.0, 120.0, 0.32, 0.01, 0.13),
            };
            let (mut v, dur) = animal_call(f0, f1, dur, attack, decay, 10.0, 0.035, 880.0, 0.48, rng);
            // short breath burst on top of the bark
            let bark = noise(0.07, 1200.0, 220.0, 0.004, 0.025, 0.45, rng);
            for (i, n) in bark.iter().enumerate() {
                if i < v.len() {
                    v[i] += n;
                }
            }
            (v, dur)
        }
        MobKind::IronGolem => {
            let (f0, f1, dur, attack, decay) = match text {
                "ambient" => (76.0, 56.0, 0.72, 0.06, 0.3),
                "hurt" => (108.0, 78.0, 0.34, 0.03, 0.13),
                _ => (84.0, 42.0, 0.75, 0.04, 0.3),
            };
            let (mut v, dur) = animal_call(f0, f1, dur, attack, decay, 1.6, 0.012, 400.0, 0.55, rng);
            let scrape = noise(dur, 700.0, 180.0, 0.05, decay, 0.3, rng);
            for (i, n) in scrape.iter().enumerate() {
                if i < v.len() {
                    v[i] += n;
                }
            }
            (v, dur)
        }
        MobKind::Horse => {
            let (f0, f1, dur, attack, decay) = match text {
                "ambient" => (300.0, 220.0, 0.46, 0.03, 0.2),
                "hurt" => (380.0, 290.0, 0.26, 0.015, 0.1),
                _ => (320.0, 160.0, 0.5, 0.025, 0.22),
            };
            animal_call(f0, f1, dur, attack, decay, 8.0, 0.055, 1100.0, 0.3, rng)
        }
        MobKind::Enderman => {
            let (f0, f1, dur, attack, decay) = match text {
                "ambient" => (190.0, 130.0, 0.5, 0.05, 0.2),
                "hurt" => (260.0, 170.0, 0.3, 0.01, 0.1),
                _ => (210.0, 80.0, 0.55, 0.02, 0.22),
            };
            let mut v = sweep(f0, f1, dur, Wave::Sine, attack, decay, 0.8, 7.0, 0.04);
            let mut nz = noise(dur, 2200.0, 500.0, attack, decay, 0.35, rng);
            for (i, n) in nz.iter().enumerate() { if i < v.len() { v[i] += n; } }
            (v, dur)
        }
        MobKind::EnderDragon => {
            let (f0, f1, dur, decay) = match text {
                "ambient" => (95.0, 70.0, 1.1, 0.5),
                "hurt" => (130.0, 95.0, 0.45, 0.18),
                _ => (110.0, 45.0, 1.3, 0.55),
            };
            animal_call(f0, f1, dur, 0.06, decay, 2.0, 0.02, 520.0, 0.6, rng)
        }
        MobKind::Raider => {
            let (f0, f1, dur, decay) = match text {
                "ambient" => (150.0, 120.0, 0.28, 0.12),
                "hurt" => (190.0, 145.0, 0.2, 0.08),
                _ => (160.0, 90.0, 0.36, 0.14),
            };
            animal_call(f0, f1, dur, 0.015, decay, 0.0, 0.02, 760.0, 0.35, rng)
        }
        MobKind::AncientGolem => {
            let (f0, f1, dur, decay) = match text {
                "ambient" => (68.0, 48.0, 0.9, 0.4),
                "hurt" => (96.0, 68.0, 0.4, 0.16),
                _ => (76.0, 36.0, 1.0, 0.42),
            };
            let mut v = sweep(f0, f1, dur, Wave::Saw, 0.04, decay, 0.85, 2.5, 0.02);
            let nz = noise(dur, 600.0, 140.0, 0.04, decay, 0.4, rng);
            for (i, n) in nz.iter().enumerate() { if i < v.len() { v[i] += n; } }
            synth::lowpass(&mut v, 480.0, SR);
            (v, dur)
        }
        MobKind::Scorpion => {
            let (f0, f1, dur, decay) = match text {
                "ambient" => (300.0, 240.0, 0.18, 0.07),
                "hurt" => (360.0, 260.0, 0.14, 0.05),
                _ => (320.0, 180.0, 0.24, 0.08),
            };
            let (v, dur) = animal_call(f0, f1, dur, 0.008, decay, 0.0, 0.02, 1800.0, 0.35, rng);
            let mut out = v;
            let click = noise(dur, 1800.0, 500.0, 0.004, decay, 0.3, rng);
            for (i, n) in click.iter().enumerate() { if i < out.len() { out[i] += n; } }
            (out, dur)
        }
        MobKind::CrystalCrawler => {
            let (f0, f1, dur, decay) = match text {
                "ambient" => (420.0, 340.0, 0.2, 0.08),
                "hurt" => (500.0, 380.0, 0.14, 0.05),
                _ => (460.0, 260.0, 0.28, 0.1),
            };
            animal_call(f0, f1, dur, 0.01, decay, 0.0, 0.02, 1500.0, 0.3, rng)
        }
        MobKind::IceWraith => {
            let (f0, f1, dur, decay) = match text {
                "ambient" => (520.0, 380.0, 0.8, 0.32),
                "hurt" => (620.0, 440.0, 0.35, 0.14),
                _ => (480.0, 240.0, 0.9, 0.36),
            };
            animal_call(f0, f1, dur, 0.05, decay, 0.7, 0.03, 900.0, 0.5, rng)
        }
        MobKind::CrystalWarden => {
            let (f0, f1, dur, decay) = match text {
                "ambient" => (150.0, 110.0, 1.0, 0.42),
                "hurt" => (190.0, 140.0, 0.45, 0.18),
                _ => (160.0, 70.0, 1.2, 0.45),
            };
            let mut v = sweep(f0, f1, dur, Wave::Saw, 0.05, decay, 0.7, 3.2, 0.02);
            let chime = sweep(f0 * 4.0, f0 * 5.0, dur * 0.7, Wave::Sine, 0.01, decay * 1.4, 0.35, 5.0, 0.01);
            for (i, c) in chime.iter().enumerate() { if i < v.len() { v[i] += c; } }
            synth::lowpass(&mut v, 2200.0, SR);
            (v, dur)
        }
        MobKind::SkyWarden => {
            let (f0, f1, dur, decay) = match text {
                "ambient" => (170.0, 120.0, 1.0, 0.4),
                "hurt" => (210.0, 150.0, 0.42, 0.16),
                _ => (180.0, 80.0, 1.15, 0.44),
            };
            let mut v = sweep(f0, f1, dur, Wave::Sine, 0.06, decay, 0.7, 4.5, 0.03);
            let chime = sweep(f0 * 3.5, f0 * 5.2, dur * 0.6, Wave::Sine, 0.02, decay * 1.3, 0.3, 6.0, 0.02);
            for (i, c) in chime.iter().enumerate() { if i < v.len() { v[i] += c; } }
            synth::lowpass(&mut v, 2000.0, SR);
            (v, dur)
        }
        MobKind::Lich => {
            let (f0, f1, dur, decay) = match text {
                "ambient" => (96.0, 74.0, 1.05, 0.42),
                "hurt" => (128.0, 92.0, 0.4, 0.16),
                _ => (104.0, 55.0, 1.2, 0.45),
            };
            let mut v = sweep(f0, f1, dur, Wave::Saw, 0.08, decay, 0.65, 2.6, 0.02);
            let ghost = sweep(f0 * 2.01, f1 * 2.6, dur * 0.8, Wave::Sine, 0.03, decay * 1.2, 0.3, 4.0, 0.02);
            for (i, g) in ghost.iter().enumerate() { if i < v.len() { v[i] += g; } }
            synth::lowpass(&mut v, 1400.0, SR);
            (v, dur)
        }
        MobKind::ArenaChampion => {
            let (f0, f1, dur, decay) = match text {
                "ambient" => (132.0, 118.0, 0.75, 0.3),
                "hurt" => (176.0, 132.0, 0.32, 0.12),
                _ => (140.0, 70.0, 0.95, 0.34),
            };
            let mut v = sweep(f0, f1, dur, Wave::Saw, 0.03, decay, 0.8, 3.0, 0.03);
            let brass = sweep(f0 * 1.5, f1 * 1.6, dur * 0.8, Wave::Sine, 0.02, decay, 0.35, 2.0, 0.02);
            for (i, b) in brass.iter().enumerate() { if i < v.len() { v[i] += b; } }
            synth::lowpass(&mut v, 1700.0, SR);
            (v, dur)
        }
        MobKind::CaveBrute => {
            let (f0, f1, dur, decay) = match text {
                "ambient" => (74.0, 54.0, 0.85, 0.34),
                "hurt" => (104.0, 78.0, 0.36, 0.14),
                _ => (82.0, 38.0, 1.05, 0.4),
            };
            let mut v = sweep(f0, f1, dur, Wave::Saw, 0.04, decay, 0.8, 2.2, 0.03);
            let grind = noise(dur * 0.8, 520.0, 140.0, 0.03, decay, 0.5, rng);
            for (i, n) in grind.iter().enumerate() { if i < v.len() { v[i] += n; } }
            synth::lowpass(&mut v, 600.0, SR);
            (v, dur)
        }
        MobKind::Parrot => {
            let (f0, f1, dur, decay) = match text {
                "ambient" => (1250.0, 1650.0, 0.14, 0.06),
                "hurt" => (1500.0, 1900.0, 0.1, 0.04),
                _ => (1350.0, 800.0, 0.2, 0.08),
            };
            let mut v = sweep(f0, f1, dur, Wave::Sine, 0.006, decay, 0.55, 8.0, 0.02);
            let nz = noise(dur * 0.7, 3400.0, 1800.0, 0.004, decay * 0.6, 0.2, rng);
            for (i, n) in nz.iter().enumerate() { if i < v.len() { v[i] += n; } }
            (v, dur)
        }
        MobKind::Cat => {
            let (f0, f1, dur, decay) = match text {
                "ambient" => (620.0, 480.0, 0.42, 0.18),
                "hurt" => (780.0, 640.0, 0.2, 0.08),
                _ => (560.0, 300.0, 0.45, 0.2),
            };
            animal_call(f0, f1, dur, 0.03, decay, 6.0, 0.025, 1800.0, 0.25, rng)
        }
        MobKind::FrostTitan => {
            let (f0, f1, dur, decay) = match text {
                "ambient" => (62.0, 42.0, 1.1, 0.45),
                "hurt" => (88.0, 62.0, 0.45, 0.18),
                _ => (70.0, 32.0, 1.3, 0.48),
            };
            let mut v = sweep(f0, f1, dur, Wave::Saw, 0.05, decay, 0.85, 1.8, 0.02);
            let nz = noise(dur, 900.0, 180.0, 0.05, decay, 0.45, rng);
            for (i, n) in nz.iter().enumerate() { if i < v.len() { v[i] += n; } }
            synth::lowpass(&mut v, 520.0, SR);
            (v, dur)
        }
    }
}

fn render_sfx(ev: Sfx) -> Clip {
    let mut rng = Rng::new(match ev {
        Sfx::PlayerHurt => 11,
        Sfx::PlayerDeath => 12,
        Sfx::Eat => 13,
        Sfx::CraftFail => 14,
        Sfx::Pickup => 15,
        Sfx::ToolBreak => 16,
        Sfx::Splash => 17,
        Sfx::Swim => 18,
        Sfx::Land => 19,
        Sfx::UiClick => 20,
        Sfx::UiOpen => 21,
        Sfx::UiClose => 22,
        Sfx::Craft => 23,
        Sfx::OpenStation(_) => 24,
        Sfx::FurnaceDone => 25,
        Sfx::BowShoot => 26,
        Sfx::ArrowHit => 27,
        Sfx::CreeperHiss => 28,
        Sfx::Explosion => 29,
        Sfx::MobAmbient(_) => 30,
        Sfx::MobHurt(_) => 31,
        Sfx::MobDeath(_) => 32,
        Sfx::VillagerAmbient => 33,
        Sfx::VillagerHurt => 34,
        Sfx::VillagerDeath => 35,
        Sfx::LavaSizzle => 36,
        Sfx::FireCrackle => 37,
        Sfx::Thunder => 38,
        _ => 40,
    });
    let samples = match ev {
        Sfx::BlockBreak(id) => render_block(id, BlockAction::Break),
        Sfx::BlockPlace(id) => render_block(id, BlockAction::Place),
        Sfx::Footstep(id) => render_block(id, BlockAction::Footstep),
        Sfx::MiningHit(id) => render_block(id, BlockAction::MiningHit),
        Sfx::PlayerHurt => {
            let thud = sweep(108.0, 60.0, 0.2, Wave::Sine, 0.004, 0.08, 0.9, 0.0, 0.0);
            let mut voice = sweep(145.0, 108.0, 0.16, Wave::Saw, 0.012, 0.055, 0.3, 0.0, 0.0);
            synth::lowpass(&mut voice, 620.0, SR);
            let nz = noise(0.18, 850.0, 130.0, 0.012, 0.06, 0.55, &mut rng);
            mix_all(&[(0.0, thud), (0.012, voice), (0.0, nz)], 0.26, 0.68)
        }
        Sfx::PlayerDeath => {
            let mut voice = sweep(132.0, 68.0, 0.55, Wave::Saw, 0.025, 0.2, 0.32, 0.0, 0.0);
            synth::lowpass(&mut voice, 520.0, SR);
            let breath = noise(0.62, 650.0, 100.0, 0.03, 0.24, 0.5, &mut rng);
            let thud = sweep(88.0, 46.0, 0.38, Wave::Sine, 0.005, 0.15, 0.9, 0.0, 0.0);
            mix_all(&[(0.0, voice), (0.04, breath), (0.36, thud)], 0.82, 0.72)
        }
        Sfx::Eat => {
            let mut parts = Vec::new();
            for c in 0..4 {
                let nz = noise(0.055, 1500.0, 260.0, 0.004, 0.02, 0.75, &mut rng);
                parts.push((c as f32 * 0.065 + rng.range(0.0, 0.012), nz));
            }
            let mut crunch = noise(0.22, 480.0, 0.0, 0.01, 0.09, 0.35, &mut rng);
            synth::lowpass(&mut crunch, 500.0, SR);
            parts.push((0.0, crunch));
            mix_all(&parts, 0.3, 0.6)
        }
        Sfx::CraftFail => {
            let mut parts = Vec::new();
            for k in 0..2 {
                let mut knock = noise(0.09, 380.0, 70.0, 0.003, 0.035, 0.8, &mut rng);
                synth::lowpass(&mut knock, 420.0, SR);
                let thud = sweep(95.0, 68.0, 0.09, Wave::Sine, 0.003, 0.035, 0.75, 0.0, 0.0);
                parts.push((k as f32 * 0.11, knock));
                parts.push((k as f32 * 0.11, thud));
            }
            mix_all(&parts, 0.22, 0.55)
        }
        Sfx::Pickup => {
            let mut nz = noise(0.06, 1700.0, 380.0, 0.002, 0.02, 0.75, &mut rng);
            synth::lowpass(&mut nz, 1900.0, SR);
            let thump = sweep(190.0, 150.0, 0.06, Wave::Sine, 0.004, 0.025, 0.65, 0.0, 0.0);
            mix_all(&[(0.0, nz), (0.0, thump)], 0.09, 0.5)
        }
        Sfx::ToolBreak => {
            let mut snap = noise(0.11, 6000.0, 1100.0, 0.001, 0.025, 0.85, &mut rng);
            synth::lowpass(&mut snap, 6500.0, SR);
            let mut crunch = noise(0.16, 900.0, 150.0, 0.004, 0.06, 0.6, &mut rng);
            synth::lowpass(&mut crunch, 1200.0, SR);
            let thud = sweep(125.0, 80.0, 0.14, Wave::Sine, 0.003, 0.05, 0.65, 0.0, 0.0);
            mix_all(&[(0.0, snap), (0.01, crunch), (0.0, thud)], 0.22, 0.68)
        }
        Sfx::Splash => {
            let a = noise(0.45, 1900.0, 120.0, 0.004, 0.16, 0.9, &mut rng);
            let b = noise(0.35, 700.0, 80.0, 0.02, 0.14, 0.5, &mut rng);
            mix_all(&[(0.0, a), (0.05, b)], 0.5, 0.8)
        }
        Sfx::Swim => {
            let mut v = noise(0.3, 1100.0, 190.0, 0.05, 0.12, 0.55, &mut rng);
            for (i, s) in v.iter_mut().enumerate() {
                let t = i as f32 / SR as f32;
                *s *= 0.75 + 0.25 * (TAU * 6.0 * t).sin();
            }
            finish(v, 0.46)
        }
        Sfx::Land => {
            let thud = sweep(82.0, 52.0, 0.16, Wave::Sine, 0.003, 0.06, 0.9, 0.0, 0.0);
            let nz = noise(0.12, 500.0, 0.0, 0.002, 0.04, 0.6, &mut rng);
            mix_all(&[(0.0, thud), (0.0, nz)], 0.2, 0.8)
        }
        Sfx::UiClick => {
            let tick = noise(0.032, 2600.0, 600.0, 0.001, 0.011, 0.85, &mut rng);
            let thump = tone(250.0, 0.035, Wave::Sine, 0.001, 0.012, 0.45);
            mix_all(&[(0.0, tick), (0.0, thump)], 0.05, 0.42)
        }
        Sfx::UiOpen => {
            let mut whoosh = noise(0.2, 1500.0, 260.0, 0.04, 0.08, 0.55, &mut rng);
            synth::lowpass(&mut whoosh, 1800.0, SR);
            let wood = sweep(185.0, 145.0, 0.1, Wave::Sine, 0.004, 0.04, 0.65, 0.0, 0.0);
            mix_all(&[(0.0, whoosh), (0.01, wood)], 0.24, 0.5)
        }
        Sfx::UiClose => {
            let mut whoosh = noise(0.16, 1100.0, 200.0, 0.03, 0.07, 0.5, &mut rng);
            synth::lowpass(&mut whoosh, 1300.0, SR);
            let wood = sweep(160.0, 120.0, 0.09, Wave::Sine, 0.004, 0.035, 0.6, 0.0, 0.0);
            mix_all(&[(0.0, whoosh), (0.0, wood)], 0.19, 0.46)
        }
        Sfx::Craft => {
            let mut parts = Vec::new();
            for k in 0..3 {
                let mut tap = noise(0.055, 1400.0, 300.0, 0.002, 0.02, 0.8, &mut rng);
                synth::lowpass(&mut tap, 1700.0, SR);
                let knock = sweep(210.0 - k as f32 * 18.0, 170.0 - k as f32 * 12.0, 0.07, Wave::Sine, 0.003, 0.03, 0.6, 0.0, 0.0);
                let at = k as f32 * 0.085 + rng.range(0.0, 0.01);
                parts.push((at, tap));
                parts.push((at, knock));
            }
            mix_all(&parts, 0.3, 0.55)
        }
        Sfx::OpenStation(id) => {
            let base = render_block(id, BlockAction::Place);
            let mut creak = noise(0.22, 1250.0, 220.0, 0.05, 0.09, 0.5, &mut rng);
            synth::lowpass(&mut creak, 1500.0, SR);
            let mut out = vec![0.0f32; base.len().max(creak.len() + 900).max(1)];
            for (i, &s) in base.iter().enumerate() {
                if i < out.len() {
                    out[i] += s * 0.65;
                }
            }
            add_at(&mut out, 441, &creak, 0.45);
            finish(out, 0.64)
        }
        Sfx::FurnaceDone => {
            // soft steam puff with a quiet metal tink
            let puff = noise(0.36, 3600.0, 650.0, 0.05, 0.12, 0.5, &mut rng);
            let tink = tone(880.0, 0.26, Wave::Sine, 0.003, 0.1, 0.42);
            let overtone = tone(1320.0, 0.18, Wave::Sine, 0.003, 0.07, 0.16);
            mix_all(&[(0.0, puff), (0.02, tink), (0.02, overtone)], 0.4, 0.5)
        }
        Sfx::MobAmbient(k) => {
            let (mut v, dur) = mob_voice(k, "ambient", &mut rng);
            if k == MobKind::Creeper {
                v = noise(dur, 5200.0, 1500.0, 0.02, dur * 0.5, 0.4, &mut rng);
            }
            finish(v, 0.55)
        }
        Sfx::MobHurt(k) => {
            let (mut v, dur) = mob_voice(k, "hurt", &mut rng);
            if k == MobKind::Creeper {
                v = noise(dur, 5600.0, 1700.0, 0.01, dur * 0.45, 0.55, &mut rng);
            }
            let _ = dur;
            finish(v, 0.62)
        }
        Sfx::MobDeath(k) => {
            let (mut v, _dur) = mob_voice(k, "death", &mut rng);
            if k == MobKind::Creeper {
                v = noise(0.4, 4400.0, 1200.0, 0.01, 0.18, 0.52, &mut rng);
            }
            finish(v, 0.62)
        }
        Sfx::Thunder => {
            // distant lightning: sharp crack followed by a long rolling rumble
            let crack = noise(0.28, 6000.0, 900.0, 0.001, 0.08, 0.9, &mut rng);
            let mut rumble = noise(1.8, 140.0, 0.0, 0.03, 0.65, 1.0, &mut rng);
            synth::soft_limit(&mut rumble, 0.85);
            let roll = noise(0.9, 380.0, 40.0, 0.2, 0.35, 0.5, &mut rng);
            mix_all(&[(0.0, crack), (0.02, rumble), (0.35, roll)], 1.9, 0.9)
        }
        Sfx::FireCrackle => {
            // dry crackling: filtered noise bed with a few sharp pops
            let bed = noise(0.5, 3200.0, 600.0, 0.02, 0.22, 0.55, &mut rng);
            let mut parts: Vec<(f32, Vec<f32>)> = vec![(0.0, bed)];
            for k in 0..4 {
                let at = 0.04 + k as f32 * 0.1 + rng.range(0.0, 0.03);
                let mut pop = noise(0.03, 6000.0, 1200.0, 0.001, 0.012, 0.9, &mut rng);
                synth::soft_limit(&mut pop, 0.7);
                parts.push((at, pop));
            }
            mix_all(&parts, 0.55, 0.72)
        }
        Sfx::LavaSizzle => {
            // steam hiss when water meets lava or something touches it
            let hiss = noise(0.55, 6000.0, 1400.0, 0.01, 0.2, 0.8, &mut rng);
            let mut rumble = noise(0.5, 240.0, 0.0, 0.03, 0.2, 0.5, &mut rng);
            synth::soft_limit(&mut rumble, 0.5);
            mix_all(&[(0.0, hiss), (0.0, rumble)], 0.62, 0.72)
        }
        Sfx::VillagerAmbient => {
            // soft murmured "hmm"
            let (v, _) = animal_call(122.0, 108.0, 0.36, 0.05, 0.16, 4.5, 0.02, 680.0, 0.18, &mut rng);
            finish(v, 0.5)
        }
        Sfx::VillagerHurt => {
            let (v, _) = animal_call(162.0, 112.0, 0.22, 0.012, 0.085, 0.0, 0.0, 780.0, 0.28, &mut rng);
            finish(v, 0.56)
        }
        Sfx::VillagerDeath => {
            let (v, dur) = animal_call(150.0, 70.0, 0.5, 0.02, 0.2, 0.0, 0.0, 680.0, 0.22, &mut rng);
            let thud = sweep(88.0, 52.0, 0.3, Wave::Sine, 0.004, 0.13, 0.75, 0.0, 0.0);
            mix_all(&[(0.0, v), (dur * 0.6, thud)], 0.68, 0.58)
        }
        Sfx::BowShoot => {
            let mut twang = sweep(195.0, 138.0, 0.18, Wave::Sine, 0.002, 0.06, 0.85, 0.0, 0.0);
            let mut lower = sweep(96.0, 72.0, 0.16, Wave::Sine, 0.004, 0.06, 0.5, 0.0, 0.0);
            synth::lowpass(&mut twang, 900.0, SR);
            synth::lowpass(&mut lower, 500.0, SR);
            let mut air = noise(0.16, 3600.0, 900.0, 0.015, 0.05, 0.45, &mut rng);
            synth::lowpass(&mut air, 4200.0, SR);
            mix_all(&[(0.0, twang), (0.0, lower), (0.02, air)], 0.22, 0.6)
        }
        Sfx::ArrowHit => {
            let thock = noise(0.12, 1400.0, 150.0, 0.002, 0.035, 0.9, &mut rng);
            let body = tone(185.0, 0.12, Wave::Sine, 0.002, 0.04, 0.7);
            mix_all(&[(0.0, thock), (0.0, body)], 0.16, 0.78)
        }
        Sfx::CreeperHiss => {
            let n = (1.25 * SR as f32) as usize;
            let mut v: Vec<f32> = (0..n).map(|_| rng.range(-1.0, 1.0)).collect();
            synth::highpass(&mut v, 1400.0, SR);
            synth::highpass(&mut v, 900.0, SR);
            for (i, s) in v.iter_mut().enumerate() {
                let t = i as f32 / SR as f32;
                let k = (t / 1.25).clamp(0.0, 1.0);
                *s *= (0.05 + 0.95 * k * k) * (0.8 + 0.2 * (TAU * 9.0 * t).sin());
            }
            finish(v, 0.75)
        }
        Sfx::Explosion => {
            let sub = sweep(60.0, 32.0, 1.1, Wave::Sine, 0.004, 0.35, 0.95, 0.0, 0.0);
            let rumble = noise(1.1, 260.0, 0.0, 0.003, 0.3, 1.0, &mut rng);
            let crack = noise(0.25, 9000.0, 900.0, 0.001, 0.07, 0.8, &mut rng);
            mix_all(&[(0.0, sub), (0.0, rumble), (0.0, crack)], 1.2, 0.92)
        }
    };
    Clip { data: samples.into(), channels: 1, sample_rate: SR, looped: false }
}

// ---------------------------------------------------------------------------
// Loops
// ---------------------------------------------------------------------------

fn crossfade_loop(raw: Vec<f32>, loop_frames: usize, fade_frames: usize) -> Vec<f32> {
    let mut out = vec![0.0f32; loop_frames * 2];
    for i in 0..loop_frames {
        let s = if i < fade_frames {
            let t = i as f32 / fade_frames as f32;
            t * t * (3.0 - 2.0 * t)
        } else {
            1.0
        };
        for c in 0..2 {
            let head = raw[i * 2 + c];
            let tail = if i < fade_frames { raw[(loop_frames + i) * 2 + c] } else { 0.0 };
            out[i * 2 + c] = head * s + tail * (1.0 - s);
        }
    }
    out
}

fn synth_loop(kind: LoopKind) -> Clip {
    let (loop_secs, fade_secs) = match kind {
        LoopKind::MusicMenu | LoopKind::MusicDay | LoopKind::MusicNight | LoopKind::MusicCave => (10.0f32, 1.2f32),
        _ => (8.0f32, 1.0f32),
    };
    let loop_frames = (loop_secs * SR as f32) as usize;
    let fade_frames = (fade_secs * SR as f32) as usize;
    let total = loop_frames + fade_frames;
    let mut raw = vec![0.0f32; total * 2];
    match kind {
        LoopKind::Wind => fill_wind(&mut raw, loop_secs),
        LoopKind::Cave => fill_cave_ambience(&mut raw, loop_secs),
        LoopKind::Water => fill_water(&mut raw, loop_secs),
        LoopKind::Rain => fill_rain(&mut raw, loop_secs),
        music => fill_music(&mut raw, loop_secs, music),
    }
    let mut out = crossfade_loop(raw, loop_frames, fade_frames);
    synth::soft_limit(&mut out, 0.72);
    Clip { data: out.into(), channels: 2, sample_rate: SR, looped: true }
}

/// Generate filtered noise layers for a stereo bed with periodic modulation, then add them.
fn fill_wind(raw: &mut [f32], loop_secs: f32) {
    let frames = raw.len() / 2;
    let mut layers: [(f32, f32, f32); 3] = [(380.0, 0.5, 0.0), (850.0, 0.28, 1.0), (150.0, 0.35, 2.0)];
    let _ = &mut layers;
    for c in 0..2 {
        let mut rng = Rng::new(0x3333 + c as u64 * 17);
        let mut n_lo: Vec<f32> = (0..frames).map(|_| rng.range(-1.0, 1.0)).collect();
        let mut n_hi: Vec<f32> = (0..frames).map(|_| rng.range(-1.0, 1.0)).collect();
        synth::lowpass(&mut n_lo, 320.0, SR);
        synth::lowpass(&mut n_lo, 500.0, SR);
        synth::lowpass(&mut n_hi, 900.0, SR);
        synth::highpass(&mut n_hi, 250.0, SR);
        for i in 0..frames {
            let t = i as f32 / SR as f32;
            let w = TAU * t / loop_secs;
            let gust = 0.55 + 0.25 * (w * 2.0 + c as f32 * 0.6).sin() + 0.18 * (w * 3.0 + 1.0).sin() + 0.08 * (w * 5.0).sin();
            let swish = 0.5 + 0.5 * (w * 1.0 + c as f32 * 0.4 + 0.5).sin();
            raw[i * 2 + c] = n_lo[i] * 2.2 * gust + n_hi[i] * 1.4 * gust * swish;
        }
    }
}

fn fill_cave_ambience(raw: &mut [f32], loop_secs: f32) {
    let frames = raw.len() / 2;
    for c in 0..2 {
        let mut rng = Rng::new(0x4444 + c as u64 * 23);
        let mut rumble: Vec<f32> = (0..frames).map(|_| rng.range(-1.0, 1.0)).collect();
        synth::lowpass(&mut rumble, 130.0, SR);
        synth::lowpass(&mut rumble, 180.0, SR);
        for i in 0..frames {
            let t = i as f32 / SR as f32;
            let w = TAU * t / loop_secs;
            let drone = synth::sine(41.0 * t) * 0.5 + synth::sine(61.5 * t + 0.3) * 0.28;
            let swell = 0.6 + 0.3 * (w * 1.0 + c as f32 * 0.5).sin();
            raw[i * 2 + c] += drone * 0.34 * swell + rumble[i] * 3.0 * (0.7 + 0.3 * (w * 2.0 + c as f32).sin());
        }
    }
    // sparse drips inside the loop, panned left/right
    let drips: [(f32, f32, f32); 5] = [(1.1, 1450.0, -0.6), (2.7, 1180.0, 0.5), (4.2, 1620.0, -0.2), (5.6, 1300.0, 0.7), (6.9, 1520.0, -0.5)];
    for (at, hz, pan) in drips {
        let s = sweep(hz, hz * 0.88, 0.16, Wave::Sine, 0.002, 0.05, 0.8, 0.0, 0.0);
        let start = (at * SR as f32) as usize;
        let gl = 0.25 * (1.0 - pan) * 0.5 + 0.1;
        let gr = 0.25 * (1.0 + pan) * 0.5 + 0.1;
        for (i, &v) in s.iter().enumerate() {
            let idx = start + i;
            if idx * 2 + 1 < raw.len() {
                raw[idx * 2] += v * gl;
                raw[idx * 2 + 1] += v * gr;
            }
        }
    }
}

fn fill_water(raw: &mut [f32], loop_secs: f32) {
    let frames = raw.len() / 2;
    for c in 0..2 {
        let mut rng = Rng::new(0x5555 + c as u64 * 31);
        let mut stream: Vec<f32> = (0..frames).map(|_| rng.range(-1.0, 1.0)).collect();
        synth::lowpass(&mut stream, 1300.0, SR);
        synth::lowpass(&mut stream, 800.0, SR);
        synth::highpass(&mut stream, 220.0, SR);
        for i in 0..frames {
            let t = i as f32 / SR as f32;
            let w = TAU * t / loop_secs;
            let babble = 0.55 + 0.2 * (w * 3.0 + c as f32 * 0.8).sin() + 0.15 * (w * 5.0 + 1.7).sin() + 0.1 * (w * 7.0 + 0.4).sin();
            raw[i * 2 + c] += stream[i] * 2.6 * babble;
        }
    }
    // bubbles at deterministic slots
    let mut rng = Rng::new(0x5B0B);
    for b in 0..14 {
        let at = 0.35 + b as f32 * (loop_secs - 0.9) / 14.0 + rng.range(0.0, 0.12);
        let hz = rng.range(600.0, 1500.0);
        let s = sweep(hz, hz * 1.35, 0.055, Wave::Sine, 0.003, 0.02, 0.6, 0.0, 0.0);
        let pan = rng.range(-0.7, 0.7);
        let start = (at * SR as f32) as usize;
        let gl = 0.16 * (1.0 - pan) + 0.03;
        let gr = 0.16 * (1.0 + pan) + 0.03;
        for (i, &v) in s.iter().enumerate() {
            let idx = start + i;
            if idx * 2 + 1 < raw.len() {
                raw[idx * 2] += v * gl;
                raw[idx * 2 + 1] += v * gr;
            }
        }
    }
}

/// Steady rain bed: layered filtered noise with slow periodic swells (seamless loop).
fn fill_rain(raw: &mut [f32], loop_secs: f32) {
    let frames = raw.len() / 2;
    for c in 0..2 {
        let mut rng = Rng::new(0x7a1e + c as u64 * 37);
        let n = frames;
        let mut bed: Vec<f32> = (0..n).map(|_| rng.range(-1.0, 1.0)).collect();
        let mut patter: Vec<f32> = (0..n).map(|_| rng.range(-1.0, 1.0)).collect();
        synth::lowpass(&mut bed, 2400.0, SR);
        synth::lowpass(&mut bed, 3200.0, SR);
        synth::highpass(&mut bed, 500.0, SR);
        synth::lowpass(&mut patter, 5200.0, SR);
        synth::highpass(&mut patter, 1800.0, SR);
        for i in 0..n {
            let t = i as f32 / SR as f32;
            let w = TAU * t / loop_secs;
            let swell = 0.72 + 0.16 * (w * 2.0 + c as f32 * 0.5).sin() + 0.1 * (w * 3.0 + 1.2).sin();
            raw[i * 2 + c] += bed[i] * 2.1 * swell + patter[i] * 1.3 * swell;
        }
    }
}

fn fill_music(raw: &mut [f32], loop_secs: f32, kind: LoopKind) {
    let frames = raw.len() / 2;
    if kind == LoopKind::MusicCave {
        for c in 0..2 {
            let mut rng = Rng::new(0x6006 + c as u64 * 41);
            let mut air: Vec<f32> = (0..frames).map(|_| rng.range(-1.0, 1.0)).collect();
            synth::lowpass(&mut air, 150.0, SR);
            synth::lowpass(&mut air, 190.0, SR);
            for i in 0..frames {
                let t = i as f32 / SR as f32;
                let w = TAU * t / loop_secs;
                let d1 = synth::sine(55.0 * t + c as f32 * 0.15) * 0.5;
                let d2 = synth::sine(82.4 * t + 0.4) * 0.28;
                let d3 = synth::sine(110.0 * t + c as f32 * 0.25) * 0.12;
                let swell = 0.55 + 0.22 * (w * 1.0 + c as f32 * 0.4).sin() + 0.1 * (w * 2.0).sin();
                raw[i * 2 + c] += (d1 + d2 + d3) * 0.34 * swell + air[i] * 2.0 * swell;
            }
        }
        return;
    }
    let night = kind == LoopKind::MusicNight;
    let chords: [[f32; 4]; 4] = if night {
        [
            [110.00, 130.81, 164.81, 196.00], // Am9 (open)
            [87.31, 110.00, 130.81, 164.81],  // Fmaj7
            [130.81, 155.56, 196.00, 220.00], // Cmaj7-ish
            [82.41, 123.47, 146.83, 196.00],  // Em7
        ]
    } else {
        [
            [130.81, 164.81, 196.00, 246.94], // Cmaj7
            [110.00, 130.81, 164.81, 196.00], // Am7
            [87.31, 130.81, 164.81, 220.00],  // Fmaj7
            [98.00, 146.83, 164.81, 246.94],  // G6
        ]
    };
    let chord_len = loop_secs / 4.0;
    let amp = if night { 0.15 } else { 0.13 };
    for c in 0..2 {
        let detune = if c == 0 { 0.9975 } else { 1.0025 };
        for (ci, chord) in chords.iter().enumerate() {
            let start = (ci as f32 * chord_len * SR as f32) as usize;
            let dur = chord_len * 1.35; // long overlap for a soft pad
            let n = (dur * SR as f32) as usize;
            for (ni, &hz) in chord.iter().enumerate() {
                let f = hz * detune;
                let note_amp = amp * if ni == 0 { 1.0 } else { 0.72 };
                for i in 0..n {
                    let idx = start + i;
                    if idx >= frames {
                        break;
                    }
                    let t = i as f32 / SR as f32;
                    let k = t / dur;
                    let env = if k < 0.4 {
                        let q = k / 0.4;
                        q * q * (3.0 - 2.0 * q)
                    } else if k < 0.72 {
                        1.0
                    } else {
                        let r = ((k - 0.72) / 0.28).clamp(0.0, 1.0);
                        1.0 - r * r * (3.0 - 2.0 * r)
                    };
                    let drift = 1.0 + 0.0018 * (TAU * 0.17 * t + ni as f32 * 1.3).sin();
                    let ph = f * drift * t + ni as f32 * 0.37;
                    // warm rounded tone: fundamental + soft 2nd/3rd partials, no buzzy saw
                    let body = synth::sine(ph) * 0.62 + synth::sine(ph * 2.0) * 0.22 + synth::sine(ph * 3.0) * 0.07;
                    raw[idx * 2 + c] += body * env * note_amp;
                }
            }
        }
        // airy bed
        let mut rng = Rng::new(0x9a11 + c as u64 * 43);
        let mut air: Vec<f32> = (0..frames).map(|_| rng.range(-1.0, 1.0)).collect();
        synth::lowpass(&mut air, 620.0, SR);
        synth::lowpass(&mut air, 900.0, SR);
        synth::highpass(&mut air, 90.0, SR);
        for i in 0..frames {
            let t = i as f32 / SR as f32;
            let w = TAU * t / loop_secs;
            let swell = 0.7 + 0.18 * (w * 1.0 + c as f32 * 0.5).sin() + 0.08 * (w * 2.0 + 0.6).sin();
            raw[i * 2 + c] += air[i] * 0.16 * swell;
        }
        // a few far-away soft chimes for night/menu colour
        if night || kind == LoopKind::MusicMenu {
            let notes = if night { [329.63f32, 440.0, 392.0, 293.66] } else { [392.0f32, 523.25, 493.88, 440.0] };
            let step = loop_secs / notes.len() as f32;
            for (ni, &hz) in notes.iter().enumerate() {
                let at = ni as f32 * step + step * 0.4;
                let start = (at * SR as f32) as usize;
                let n = (1.8 * SR as f32) as usize;
                for i in 0..n {
                    let idx = start + i;
                    if idx >= frames {
                        break;
                    }
                    let t = i as f32 / SR as f32;
                    let env = synth::env_ad(t, 0.06, 0.55);
                    let v = (synth::sine(hz * detune * t) * 0.7 + synth::sine(hz * detune * 2.0 * t) * 0.15) * env * 0.035;
                    let pan_gain = if c == 0 { if ni % 2 == 0 { 1.0 } else { 0.35 } } else if ni % 2 == 0 { 0.35 } else { 1.0 };
                    raw[idx * 2 + c] += v * pan_gain;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::BLOCK_COUNT;

    fn rms(s: &[f32]) -> f32 {
        if s.is_empty() {
            return 0.0;
        }
        (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt()
    }

    fn band_ratio(s: &[f32], cutoff: f32, high: bool) -> f32 {
        let mut v = s.to_vec();
        if high {
            synth::highpass(&mut v, cutoff, SR);
        } else {
            synth::lowpass(&mut v, cutoff, SR);
        }
        let base = rms(s).max(1e-9);
        rms(&v) / base
    }

    /// Cheap perceptual fingerprint: length, zero-cross rate, high/low band ratios, rms.
    fn fingerprint(s: &[f32]) -> [f32; 5] {
        let n = s.len().max(1);
        let len_s = n as f32 / SR as f32;
        let mut zc = 0usize;
        for w in s.windows(2) {
            if (w[0] >= 0.0) != (w[1] >= 0.0) {
                zc += 1;
            }
        }
        let zcr = zc as f32 / n as f32;
        [
            len_s,
            zcr,
            band_ratio(s, 1600.0, true),
            band_ratio(s, 500.0, false),
            rms(s),
        ]
    }

    fn fp_dist(a: &[f32; 5], b: &[f32; 5]) -> f32 {
        (a[0] - b[0]).abs() / 0.25
            + (a[1] - b[1]).abs() * 10.0
            + (a[2] - b[2]).abs() * 4.0
            + (a[3] - b[3]).abs() * 4.0
            + (a[4] - b[4]).abs() * 4.0
    }



    #[test]
    fn block_voice_parameters_are_unique_for_every_block() {
        use std::collections::HashSet;
        let mut seen = HashSet::new();
        for id in 1..BLOCK_COUNT as u8 {
            let v = block_voice(id);
            let key = (v.family as u8, v.pitch.to_bits(), v.decay_scale.to_bits(), v.bright.to_bits(), v.harm.to_bits());
            assert!(seen.insert(key), "block {} collides with an earlier block voice", id);
        }
    }

    #[test]
    fn every_block_clip_is_sane_and_audible() {
        let mut bank = Bank::new();
        for id in 1..BLOCK_COUNT as u8 {
            for ev in [Sfx::BlockBreak(id), Sfx::BlockPlace(id), Sfx::Footstep(id), Sfx::MiningHit(id)] {
                let c = bank.sfx(ev);
                assert!(synth::is_sane(&c.data), "{:?} is not sane", ev);
                assert!(rms(&c.data) > 1e-4, "{:?} is silent", ev);
                assert_eq!(c.channels, 1);
                assert_eq!(c.sample_rate, SR);
                assert!(!c.looped);
            }
        }
    }

    #[test]
    fn block_break_clips_are_unique_per_block_type() {
        let mut bank = Bank::new();
        let ids: Vec<u8> = (1..BLOCK_COUNT as u8).filter(|&id| !block::is_liquid(id)).collect();
        assert!(ids.len() >= 60, "expected a large block registry, got {}", ids.len());
        let mut fps = Vec::new();
        let mut datas = Vec::new();
        for &id in &ids {
            let c = bank.sfx(Sfx::BlockBreak(id));
            fps.push((id, fingerprint(&c.data)));
            datas.push((id, c.data.clone()));
        }
        for i in 0..fps.len() {
            for j in (i + 1)..fps.len() {
                let d = fp_dist(&fps[i].1, &fps[j].1);
                assert!(
                    d > 0.02,
                    "break clips of blocks {} and {} are too similar (distance {:.4})",
                    fps[i].0, fps[j].0, d
                );
                assert_ne!(*datas[i].1, *datas[j].1, "blocks {} and {} produced identical samples", ids[i], ids[j]);
            }
        }
    }

    #[test]
    fn block_place_clips_are_unique_for_solid_blocks() {
        let mut bank = Bank::new();
        let ids: Vec<u8> = (1..BLOCK_COUNT as u8)
            .filter(|&id| block::is_solid(id) && !block::is_liquid(id))
            .collect();
        let mut fps = Vec::new();
        for &id in &ids {
            let c = bank.sfx(Sfx::BlockPlace(id));
            assert!(synth::is_sane(&c.data));
            fps.push((id, fingerprint(&c.data)));
        }
        for i in 0..fps.len() {
            for j in (i + 1)..fps.len() {
                let d = fp_dist(&fps[i].1, &fps[j].1);
                assert!(
                    d > 0.02,
                    "place clips of blocks {} and {} are too similar (distance {:.4})",
                    fps[i].0, fps[j].0, d
                );
            }
        }
    }



    /// Spectral centroid (Hz) and tonality (largest single bin share of total energy) using a
    /// Hann-windowed DFT over a few frames of the clip.
    pub(super) fn spectral_metrics(s: &[f32]) -> (f32, f32) {
        let win = 256usize;
        let bins = 64usize;
        let frames = s.len() / win;
        if frames == 0 {
            return (0.0, 0.0);
        }
        let pick = frames.min(5);
        let mut hann = vec![0.0f64; win];
        for (i, h) in hann.iter_mut().enumerate() {
            *h = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / win as f64).cos();
        }
        let mut spec = vec![0.0f64; bins];
        for f in 0..pick {
            let start = if pick == 1 { 0 } else { (f * (frames - 1) / (pick - 1)) * win };
            let seg = &s[start..start + win];
            for k in 1..bins {
                let w = std::f64::consts::TAU * k as f64 / win as f64;
                let mut re = 0.0f64;
                let mut im = 0.0f64;
                for (i, &x) in seg.iter().enumerate() {
                    let a = w * i as f64;
                    re += x as f64 * hann[i] * a.cos();
                    im -= x as f64 * hann[i] * a.sin();
                }
                spec[k] += re * re + im * im;
            }
        }
        let total: f64 = spec.iter().sum();
        if total <= 1e-12 {
            return (0.0, 0.0);
        }
        let mut num = 0.0f64;
        let mut max = 0.0f64;
        for k in 1..bins {
            let hz = k as f64 * SR as f64 / win as f64;
            num += hz * spec[k];
            if spec[k] > max {
                max = spec[k];
            }
        }
        ((num / total) as f32, (max / total) as f32)
    }

    /// Energy ratio above 2.5 kHz after a steep 3-pole high-pass (tinkle detector).
    fn high_band(s: &[f32]) -> f32 {
        let mut v = s.to_vec();
        for _ in 0..3 {
            synth::highpass(&mut v, 2500.0, SR);
        }
        rms(&v) / rms(s).max(1e-9)
    }

    /// Every block type must sound like its material for every action: leaves/plants rustle
    /// (mid-band noise, no ring), glass/ice ping high, stone/wood knock low, wool/earth/snow are
    /// soft thuds, sand/gravel hiss. A leaf clip may never read as glass.
    #[test]
    fn material_timbres_stay_in_their_acoustic_lane() {
        let mut bank = Bank::new();
        let mut leaf_hi_max = 0.0f32;
        let mut leaf_centroid_max = 0.0f32;
        let mut glass_hi_min = f32::MAX;
        let mut ice_hi_min = f32::MAX;
        for id in 1..BLOCK_COUNT as u8 {
            if block::is_liquid(id) {
                continue;
            }
            let v = block_voice(id);
            for ev in [Sfx::BlockBreak(id), Sfx::BlockPlace(id), Sfx::MiningHit(id)] {
                let c = bank.sfx(ev);
                let (centroid, _tonality) = spectral_metrics(&c.data);
                let hi = high_band(&c.data);
                let name = block::def(id).name;
                match v.family {
                    Family::Leaves | Family::Plant => {
                        assert!(
                            (600.0..=1900.0).contains(&centroid),
                            "{} ({:?}) should rustle in the mids, centroid {:.0} Hz",
                            name, ev, centroid
                        );
                        assert!(
                            hi < 0.15,
                            "{} ({:?}) sounds glassy/glassy-bright: {:.2} of energy above 2.5 kHz",
                            name, ev, hi
                        );
                        leaf_hi_max = leaf_hi_max.max(hi);
                        leaf_centroid_max = leaf_centroid_max.max(centroid);
                    }
                    Family::Glass => {
                        assert!(centroid > 2800.0, "glass ({:?}) should ping high, centroid {:.0} Hz", ev, centroid);
                        assert!(hi > 0.27, "glass ({:?}) must be bright, {:.2} above 2.5 kHz", ev, hi);
                        glass_hi_min = glass_hi_min.min(hi);
                    }
                    Family::Ice => {
                        assert!((1700.0..=3000.0).contains(&centroid), "ice ({:?}) should be crisp below glass, centroid {:.0} Hz", ev, centroid);
                        assert!((0.17..=0.28).contains(&hi), "ice ({:?}) should sit between leaves and glass, {:.2} above 2.5 kHz", ev, hi);
                        ice_hi_min = ice_hi_min.min(hi);
                    }
                    Family::Stone | Family::Wood | Family::Brick | Family::Terracotta | Family::Bookshelf | Family::Obsidian => {
                        assert!(centroid < 900.0, "{} ({:?}) should knock low, centroid {:.0} Hz", name, ev, centroid);
                        assert!(hi < 0.10, "{} ({:?}) should be a dull knock, {:.2} above 2.5 kHz", name, ev, hi);
                    }
                    Family::Earth | Family::Snow | Family::Wool => {
                        assert!(centroid < 500.0, "{} ({:?}) should be a soft thud, centroid {:.0} Hz", name, ev, centroid);
                        assert!(hi < 0.05, "{} ({:?}) should be muffled, {:.2} above 2.5 kHz", name, ev, hi);
                    }
                    Family::Sand | Family::Gravel => {
                        assert!((400.0..=1100.0).contains(&centroid), "{} ({:?}) should hiss softly, centroid {:.0} Hz", name, ev, centroid);
                        assert!(hi < 0.12, "{} ({:?}) should not ring, {:.2} above 2.5 kHz", name, ev, hi);
                    }
                    Family::Metal => {
                        assert!((600.0..=1200.0).contains(&centroid), "gold ({:?}) should ring in the low-mids, centroid {:.0} Hz", ev, centroid);
                        assert!(hi < 0.10, "gold ({:?}) ring is dull, {:.2} above 2.5 kHz", ev, hi);
                    }
                    Family::Liquid => {}
                }
            }
        }
        assert!(leaf_hi_max > 0.0 && glass_hi_min < f32::MAX && ice_hi_min < f32::MAX);
        assert!(
            glass_hi_min > leaf_hi_max + 0.15,
            "glass brightness ({:.2}) must clearly beat the brightest leaf/plant ({:.2})",
            glass_hi_min,
            leaf_hi_max
        );
        assert!(
            ice_hi_min > leaf_hi_max + 0.05,
            "ice ({:.2}) must stay brighter than leaves/plants ({:.2})",
            ice_hi_min,
            leaf_hi_max
        );
        assert!(leaf_centroid_max < 1900.0);
    }

    #[test]
    fn distinct_material_families_sound_different() {
        let mut bank = Bank::new();
        let picks = [STONE, OAK_PLANKS, OAK_LEAVES, GLASS, WOOL_WHITE, DIRT, GLASS + 2 /* ICE */];
        let fps: Vec<_> = picks.iter().map(|&id| (id, fingerprint(&bank.sfx(Sfx::BlockBreak(id)).data))).collect();
        for i in 0..fps.len() {
            for j in (i + 1)..fps.len() {
                assert!(fp_dist(&fps[i].1, &fps[j].1) > 0.1, "families {} and {} collapsed", fps[i].0, fps[j].0);
            }
        }
    }

    #[test]
    fn every_non_block_event_is_sane_and_audible() {
        let mobs = [
            MobKind::Pig,
            MobKind::Sheep,
            MobKind::Cow,
            MobKind::Zombie,
            MobKind::Skeleton,
            MobKind::Spider,
            MobKind::Creeper,
            MobKind::Bat,
        ];
        let mut events: Vec<Sfx> = vec![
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
            Sfx::OpenStation(CHEST),
            Sfx::OpenStation(FURNACE),
            Sfx::OpenStation(CRAFTING_TABLE),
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
        for k in mobs {
            events.push(Sfx::MobAmbient(k));
            events.push(Sfx::MobHurt(k));
            events.push(Sfx::MobDeath(k));
        }
        let mut bank = Bank::new();
        for ev in events {
            let c = bank.sfx(ev);
            assert!(synth::is_sane(&c.data), "{:?} is not sane", ev);
            assert!(rms(&c.data) > 1e-4, "{:?} is silent", ev);
            assert!(c.data.len() >= 64, "{:?} is too short", ev);
        }
    }

    #[test]
    fn bank_caches_and_is_deterministic() {
        let mut bank = Bank::new();
        let a = bank.sfx(Sfx::BlockBreak(STONE));
        let b = bank.sfx(Sfx::BlockBreak(STONE));
        assert!(Arc::ptr_eq(&a, &b), "repeated event should hit the cache");
        let c = render_sfx(Sfx::BlockBreak(STONE));
        assert_eq!(*a.data, *c.data, "synthesis must be deterministic");
        let d = render_sfx(Sfx::BlockBreak(COBBLE));
        assert_ne!(*a.data, *d.data);
    }

    #[test]
    fn loops_are_stereo_seamless_and_deterministic() {
        for kind in LoopKind::ALL {
            let c = Bank::loop_clip(kind);
            assert_eq!(c.channels, 2, "{:?} must be stereo", kind);
            assert!(c.looped);
            assert_eq!(c.sample_rate, SR);
            assert!(synth::is_sane(&c.data), "{:?} not sane", kind);
            assert!(rms(&c.data) > 1e-3, "{:?} silent", kind);
            let secs = c.data.len() as f32 / (SR as f32 * 2.0);
            assert!((8.0..=12.0).contains(&secs), "{:?} length {}s out of range", kind, secs);
            let n = c.data.len();
            assert!(n > 4);
            let (l0, r0) = (c.data[n - 2], c.data[n - 1]);
            let (l1, r1) = (c.data[0], c.data[1]);
            assert!((l0 - l1).abs() < 0.2 && (r0 - r1).abs() < 0.2, "{:?} seam click: {:.3}/{:.3}", kind, (l0 - l1).abs(), (r0 - r1).abs());
            let again = Bank::loop_clip(kind);
            assert_eq!(*c.data, *again.data, "{:?} loop must be deterministic", kind);
        }
    }
}
