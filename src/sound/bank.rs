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
        GRASS | DIRT | PODZOL | FARMLAND | SAVANNA_GRASS | CAVE_MOSS => Family::Earth,
        STONE | COBBLE | STONE_BRICKS | COAL_ORE | IRON_ORE | GOLD_ORE | DIAMOND_ORE | SPAWNER
        | MOSSY_COBBLE | SANDSTONE | BEDROCK => Family::Stone,
        SAND | RED_SAND => Family::Sand,
        GRAVEL => Family::Gravel,
        SNOW => Family::Snow,
        OAK_LOG | BIRCH_LOG | CHERRY_LOG | JUNGLE_LOG | OAK_PLANKS | CRAFTING_TABLE | FURNACE
        | CHEST => Family::Wood,
        BOOKSHELF => Family::Bookshelf,
        OAK_LEAVES | BIRCH_LEAVES | CHERRY_LEAVES | JUNGLE_LEAVES | ACACIA_LEAVES => Family::Leaves,
        TALL_GRASS | POPPY | DANDELION | CACTUS | DEAD_BUSH | DRY_GRASS | FERN | STALAGMITE
        | STALACTITE | GLOW_MUSHROOM | CAVE_MUSHROOM | TORCH => Family::Plant,
        GLASS => Family::Glass,
        ICE => Family::Ice,
        WOOL_WHITE..=WOOL_BLACK => Family::Wool,
        GOLD_BLOCK => Family::Metal,
        OBSIDIAN => Family::Obsidian,
        BRICKS => Family::Brick,
        TERRA_WHITE..=TERRA_BROWN => Family::Terracotta,
        WATER | FLOW1..=FALLING_WATER => Family::Liquid,
        _ => Family::Stone,
    }
}

fn block_voice(id: u8) -> BlockVoice {
    let id = id.min(BLOCK_COUNT as u8 - 1);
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
    let n = ((dur * SR as f32).ceil() as usize).max(64);
    let mut out = vec![0.0f32; n];
    let tag = match action {
        BlockAction::Break => 0x11u64,
        BlockAction::Place => 0x22u64,
        BlockAction::Footstep => 0x33u64,
        BlockAction::MiningHit => 0x44u64,
    };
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
        // noise layer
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
        // tonal layer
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

fn mob_voice(kind: MobKind, text: &str, rng: &mut Rng) -> (Vec<f32>, f32) {
    // returns (samples, nominal duration)
    match kind {
        MobKind::Pig => {
            if text == "ambient" {
                let a = sweep(185.0, 150.0, 0.32, Wave::Saw, 0.02, 0.16, 0.8, 28.0, 0.12);
                let mut v = a;
                synth::lowpass(&mut v, 900.0, SR);
                (v, 0.32)
            } else if text == "hurt" {
                let mut v = sweep(260.0, 190.0, 0.22, Wave::Saw, 0.008, 0.1, 0.9, 35.0, 0.1);
                synth::lowpass(&mut v, 1100.0, SR);
                (v, 0.22)
            } else {
                let mut v = sweep(230.0, 110.0, 0.5, Wave::Saw, 0.01, 0.28, 0.9, 20.0, 0.15);
                synth::lowpass(&mut v, 800.0, SR);
                (v, 0.5)
            }
        }
        MobKind::Sheep => {
            let (f0, f1, dur, dec) = match text {
                "ambient" => (235.0, 215.0, 0.5, 0.3),
                "hurt" => (300.0, 260.0, 0.3, 0.14),
                _ => (250.0, 150.0, 0.55, 0.3),
            };
            let mut v = sweep(f0, f1, dur, Wave::Saw, 0.03, dec, 0.8, 7.0, 0.06);
            synth::lowpass(&mut v, 1200.0, SR);
            (v, dur)
        }
        MobKind::Cow => {
            let (f0, f1, dur, dec) = match text {
                "ambient" => (135.0, 110.0, 0.65, 0.4),
                "hurt" => (175.0, 140.0, 0.35, 0.16),
                _ => (140.0, 85.0, 0.7, 0.35),
            };
            let mut v = sweep(f0, f1, dur, Wave::Saw, 0.05, dec, 0.85, 3.5, 0.03);
            synth::lowpass(&mut v, 520.0, SR);
            (v, dur)
        }
        MobKind::Zombie => {
            let (f0, f1, dur, dec) = match text {
                "ambient" => (95.0, 80.0, 0.6, 0.32),
                "hurt" => (125.0, 95.0, 0.32, 0.14),
                _ => (105.0, 55.0, 0.7, 0.35),
            };
            let mut v = sweep(f0, f1, dur, Wave::Saw, 0.04, dec, 0.85, 18.0, 0.08);
            let nz = noise(dur, 900.0, 200.0, 0.04, dec, 0.4, rng);
            synth::lowpass(&mut v, 650.0, SR);
            for (i, n) in nz.iter().enumerate() {
                if i < v.len() {
                    v[i] += n;
                }
            }
            (v, dur)
        }
        MobKind::Skeleton => {
            let dur = if text == "ambient" { 0.45 } else { 0.3 };
            let mut parts: Vec<(f32, Vec<f32>)> = Vec::new();
            let clicks = if text == "ambient" { 6 } else { 4 };
            for c in 0..clicks {
                let at = c as f32 * (dur / clicks as f32) * rng.range(0.7, 1.1);
                let mut nz = noise(0.05, 5000.0, 1800.0, 0.001, 0.02, 0.9, rng);
                synth::soft_limit(&mut nz, 0.8);
                parts.push((at, nz));
            }
            let out = mix_all(&parts, dur, 0.8);
            (out, dur)
        }
        MobKind::Spider => {
            let (dur, amp) = match text {
                "ambient" => (0.4, 0.5),
                "hurt" => (0.25, 0.8),
                _ => (0.5, 0.7),
            };
            let mut v = noise(dur, 6000.0, 1700.0, 0.02, dur * 0.45, amp, rng);
            synth::soft_limit(&mut v, 0.8);
            (v, dur)
        }
        MobKind::Creeper => {
            let (dur, amp, dec) = match text {
                "ambient" => (0.35, 0.4, 0.18),
                "hurt" => (0.28, 0.7, 0.12),
                _ => (0.45, 0.6, 0.22),
            };
            let mut v = noise(dur, 7000.0, 2000.0, 0.02, dec, amp, rng);
            synth::soft_limit(&mut v, 0.8);
            (v, dur)
        }
        MobKind::Bat => {
            let mut parts = Vec::new();
            let count = if text == "ambient" { 3 } else { 2 };
            for c in 0..count {
                let f = rng.range(3000.0, 3800.0);
                let s = sweep(f, f * 0.72, 0.05, Wave::Sine, 0.003, 0.02, 0.8, 0.0, 0.0);
                parts.push((c as f32 * 0.085, s));
            }
            let out = mix_all(&parts, count as f32 * 0.085 + 0.06, 0.8);
            (out, count as f32 * 0.085 + 0.06)
        }
        MobKind::Piglin => {
            let (f0, f1, dur, dec) = match text {
                "ambient" => (165.0, 140.0, 0.34, 0.17),
                "hurt" => (215.0, 170.0, 0.22, 0.1),
                _ => (175.0, 90.0, 0.45, 0.24),
            };
            let mut v = sweep(f0, f1, dur, Wave::Saw, 0.02, dec, 0.85, 18.0, 0.1);
            synth::lowpass(&mut v, 950.0, SR);
            (v, dur)
        }
        MobKind::WitherSkeleton => {
            let dur = if text == "ambient" { 0.4 } else { 0.28 };
            let mut parts: Vec<(f32, Vec<f32>)> = Vec::new();
            for c in 0..4 {
                let at = c as f32 * (dur / 4.0) * rng.range(0.8, 1.1);
                let mut nz = noise(0.05, 3800.0, 1200.0, 0.001, 0.02, 0.8, rng);
                synth::soft_limit(&mut nz, 0.75);
                parts.push((at, nz));
            }
            let out = mix_all(&parts, dur, 0.78);
            (out, dur)
        }
        MobKind::Wolf => {
            let (f0, f1, dur, dec) = match text {
                "ambient" => (460.0, 360.0, 0.2, 0.1),
                "hurt" => (560.0, 440.0, 0.16, 0.08),
                _ => (520.0, 260.0, 0.34, 0.16),
            };
            let mut v = sweep(f0, f1, dur, Wave::Saw, 0.008, dec, 0.8, 24.0, 0.06);
            synth::lowpass(&mut v, 1600.0, SR);
            (v, dur)
        }
        MobKind::IronGolem => {
            let (f0, f1, dur, dec) = match text {
                "ambient" => (92.0, 68.0, 0.7, 0.36),
                "hurt" => (130.0, 96.0, 0.36, 0.16),
                _ => (100.0, 52.0, 0.8, 0.4),
            };
            let mut v = sweep(f0, f1, dur, Wave::Saw, 0.03, dec, 0.85, 4.0, 0.03);
            let nz = noise(dur, 700.0, 180.0, 0.03, dec, 0.35, rng);
            for (i, n) in nz.iter().enumerate() {
                if i < v.len() {
                    v[i] += n;
                }
            }
            synth::lowpass(&mut v, 520.0, SR);
            (v, dur)
        }
        MobKind::Horse => {
            let (f0, f1, dur, dec) = match text {
                "ambient" => (520.0, 340.0, 0.5, 0.24),
                "hurt" => (640.0, 480.0, 0.28, 0.12),
                _ => (560.0, 300.0, 0.55, 0.26),
            };
            let mut v = sweep(f0, f1, dur, Wave::Saw, 0.02, dec, 0.8, 11.0, 0.09);
            synth::lowpass(&mut v, 1900.0, SR);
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
            let thud = sweep(130.0, 75.0, 0.22, Wave::Sine, 0.004, 0.09, 0.9, 0.0, 0.0);
            let voice = sweep(210.0, 150.0, 0.18, Wave::Saw, 0.006, 0.07, 0.45, 0.0, 0.0);
            let nz = noise(0.16, 1200.0, 150.0, 0.002, 0.05, 0.5, &mut rng);
            mix_all(&[(0.0, thud), (0.01, voice), (0.0, nz)], 0.28, 0.8)
        }
        Sfx::PlayerDeath => {
            let slide = sweep(330.0, 55.0, 0.7, Wave::Saw, 0.01, 0.4, 0.8, 0.0, 0.0);
            let mut slide = slide;
            synth::lowpass(&mut slide, 900.0, SR);
            let thud = sweep(95.0, 50.0, 0.35, Wave::Sine, 0.005, 0.15, 0.9, 0.0, 0.0);
            mix_all(&[(0.0, slide), (0.35, thud)], 0.8, 0.82)
        }
        Sfx::Eat => {
            let mut parts = Vec::new();
            for c in 0..3 {
                let nz = noise(0.06, 1900.0, 300.0, 0.002, 0.025, 0.9, &mut rng);
                parts.push((c as f32 * 0.075, nz));
            }
            mix_all(&parts, 0.28, 0.78)
        }
        Sfx::CraftFail => {
            let mut v = tone(128.0, 0.2, Wave::Square, 0.005, 0.09, 0.7);
            synth::lowpass(&mut v, 700.0, SR);
            finish(v, 0.7)
        }
        Sfx::Pickup => {
            let a = tone(660.0, 0.07, Wave::Sine, 0.004, 0.04, 0.8);
            let b = tone(990.0, 0.09, Wave::Sine, 0.004, 0.05, 0.8);
            mix_all(&[(0.0, a), (0.055, b)], 0.16, 0.75)
        }
        Sfx::ToolBreak => {
            let snap = noise(0.12, 9000.0, 1800.0, 0.001, 0.03, 0.9, &mut rng);
            let ring = tone(1750.0, 0.2, Wave::Sine, 0.001, 0.06, 0.6);
            mix_all(&[(0.0, snap), (0.0, ring)], 0.24, 0.8)
        }
        Sfx::Splash => {
            let a = noise(0.45, 1900.0, 120.0, 0.004, 0.16, 0.9, &mut rng);
            let b = noise(0.35, 700.0, 80.0, 0.02, 0.14, 0.5, &mut rng);
            mix_all(&[(0.0, a), (0.05, b)], 0.5, 0.8)
        }
        Sfx::Swim => {
            let mut v = noise(0.32, 1300.0, 220.0, 0.04, 0.13, 0.7, &mut rng);
            for (i, s) in v.iter_mut().enumerate() {
                let t = i as f32 / SR as f32;
                *s *= 0.7 + 0.3 * (TAU * 6.0 * t).sin();
            }
            finish(v, 0.6)
        }
        Sfx::Land => {
            let thud = sweep(82.0, 52.0, 0.16, Wave::Sine, 0.003, 0.06, 0.9, 0.0, 0.0);
            let nz = noise(0.12, 500.0, 0.0, 0.002, 0.04, 0.6, &mut rng);
            mix_all(&[(0.0, thud), (0.0, nz)], 0.2, 0.8)
        }
        Sfx::UiClick => {
            let click = tone(1150.0, 0.05, Wave::Sine, 0.001, 0.018, 0.8);
            let tick = noise(0.03, 7000.0, 1500.0, 0.001, 0.01, 0.5, &mut rng);
            mix_all(&[(0.0, click), (0.0, tick)], 0.07, 0.6)
        }
        Sfx::UiOpen => {
            let a = tone(520.0, 0.08, Wave::Sine, 0.004, 0.05, 0.7);
            let b = tone(780.0, 0.1, Wave::Sine, 0.004, 0.055, 0.7);
            mix_all(&[(0.0, a), (0.07, b)], 0.2, 0.62)
        }
        Sfx::UiClose => {
            let a = tone(780.0, 0.08, Wave::Sine, 0.004, 0.05, 0.7);
            let b = tone(520.0, 0.1, Wave::Sine, 0.004, 0.055, 0.7);
            mix_all(&[(0.0, a), (0.07, b)], 0.2, 0.62)
        }
        Sfx::Craft => {
            let a = tone(659.0, 0.12, Wave::Sine, 0.003, 0.06, 0.7);
            let b = tone(880.0, 0.12, Wave::Sine, 0.003, 0.06, 0.7);
            let c = tone(1108.0, 0.18, Wave::Sine, 0.003, 0.09, 0.7);
            mix_all(&[(0.0, a), (0.08, b), (0.16, c)], 0.38, 0.72)
        }
        Sfx::OpenStation(id) => {
            let base = render_block(id, BlockAction::Place);
            let creak = sweep(180.0, 270.0, 0.22, Wave::Saw, 0.03, 0.12, 0.4, 0.0, 0.0);
            let mut creak = creak;
            synth::lowpass(&mut creak, 900.0, SR);
            let mut out = vec![0.0f32; base.len().max(creak.len() + 900).max(1)];
            for (i, &s) in base.iter().enumerate() {
                if i < out.len() {
                    out[i] += s * 0.7;
                }
            }
            add_at(&mut out, 441, &creak, 0.5);
            finish(out, 0.78)
        }
        Sfx::FurnaceDone => {
            let a = tone(1318.0, 0.4, Wave::Sine, 0.003, 0.16, 0.75);
            let b = tone(2637.0, 0.3, Wave::Sine, 0.003, 0.1, 0.3);
            mix_all(&[(0.0, a), (0.0, b)], 0.45, 0.72)
        }
        Sfx::MobAmbient(k) => {
            let (mut v, dur) = mob_voice(k, "ambient", &mut rng);
            if k == MobKind::Creeper {
                v = noise(dur, 6000.0, 1900.0, 0.02, dur * 0.5, 0.45, &mut rng);
            }
            finish(v, 0.72)
        }
        Sfx::MobHurt(k) => {
            let (mut v, dur) = mob_voice(k, "hurt", &mut rng);
            if k == MobKind::Creeper {
                v = noise(dur, 7000.0, 2200.0, 0.01, dur * 0.45, 0.65, &mut rng);
            }
            let _ = dur;
            finish(v, 0.8)
        }
        Sfx::MobDeath(k) => {
            let (mut v, _dur) = mob_voice(k, "death", &mut rng);
            if k == MobKind::Creeper {
                v = noise(0.4, 5000.0, 1500.0, 0.01, 0.18, 0.6, &mut rng);
            }
            finish(v, 0.8)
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
            // soft "hmm": low voiced hum with gentle vibrato, muffled like the other mob voices
            let mut v = sweep(138.0, 122.0, 0.42, Wave::Saw, 0.03, 0.2, 0.8, 5.0, 0.04);
            synth::lowpass(&mut v, 900.0, SR);
            finish(v, 0.7)
        }
        Sfx::VillagerHurt => {
            let mut v = sweep(195.0, 140.0, 0.26, Wave::Saw, 0.008, 0.11, 0.9, 0.0, 0.0);
            synth::lowpass(&mut v, 1100.0, SR);
            finish(v, 0.78)
        }
        Sfx::VillagerDeath => {
            let mut v = sweep(175.0, 78.0, 0.58, Wave::Saw, 0.01, 0.28, 0.9, 0.0, 0.0);
            synth::lowpass(&mut v, 900.0, SR);
            let thud = sweep(95.0, 55.0, 0.3, Wave::Sine, 0.004, 0.13, 0.8, 0.0, 0.0);
            mix_all(&[(0.0, v), (0.32, thud)], 0.68, 0.8)
        }
        Sfx::BowShoot => {
            let twang = sweep(220.0, 140.0, 0.2, Wave::Saw, 0.002, 0.07, 0.75, 0.0, 0.0);
            let mut twang = twang;
            synth::lowpass(&mut twang, 1400.0, SR);
            let air = noise(0.16, 5000.0, 1400.0, 0.01, 0.05, 0.5, &mut rng);
            mix_all(&[(0.0, twang), (0.02, air)], 0.24, 0.75)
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
            synth::lowpass(&mut air, 160.0, SR);
            synth::lowpass(&mut air, 200.0, SR);
            for i in 0..frames {
                let t = i as f32 / SR as f32;
                let w = TAU * t / loop_secs;
                let d1 = synth::sine(55.0 * t + c as f32 * 0.15) * 0.5;
                let d2 = synth::sine(82.4 * t + 0.4) * 0.3;
                let d3 = synth::sine(110.0 * t + c as f32 * 0.25) * 0.16;
                let swell = 0.55 + 0.25 * (w * 1.0 + c as f32 * 0.4).sin() + 0.12 * (w * 2.0).sin();
                raw[i * 2 + c] += (d1 + d2 + d3) * 0.42 * swell + air[i] * 2.2 * swell;
            }
        }
        return;
    }
    let night = kind == LoopKind::MusicNight;
    // chord progressions (4 chords over the loop)
    let chords: [[f32; 4]; 4] = if night {
        [
            [110.00, 130.81, 164.81, 220.00], // Am
            [87.31, 110.00, 130.81, 174.61],  // F
            [130.81, 164.81, 196.00, 261.63], // C
            [82.41, 98.00, 123.47, 164.81],   // Em
        ]
    } else {
        [
            [130.81, 164.81, 196.00, 261.63], // C
            [110.00, 130.81, 164.81, 220.00], // Am
            [87.31, 110.00, 130.81, 174.61],  // F
            [98.00, 123.47, 146.83, 196.00],  // G
        ]
    };
    let chord_len = loop_secs / 4.0;
    for c in 0..2 {
        let detune = if c == 0 { 0.997 } else { 1.003 };
        for (ci, chord) in chords.iter().enumerate() {
            let start = (ci as f32 * chord_len * SR as f32) as usize;
            let dur = chord_len * 1.25; // overlap for smoothness
            let n = (dur * SR as f32) as usize;
            for (ni, &hz) in chord.iter().enumerate() {
                let f = hz * detune;
                let amp = if night { 0.28 } else { 0.24 } * if ni == 0 { 1.0 } else { 0.75 };
                let attack = if night { 0.9 } else { 0.55 };
                for i in 0..n {
                    let idx = start + i;
                    if idx >= frames {
                        break;
                    }
                    let t = i as f32 / SR as f32;
                    let k = t / dur;
                    // smooth swell: attack ramp then release
                    let env = if k < 0.35 { (k / 0.35).powi(2) * (3.0 - 2.0 * (k / 0.35)) } else if k < 0.7 { 1.0 } else { let r = (k - 0.7) / 0.3; 1.0 - r * r * (3.0 - 2.0 * r) };
                    let _ = attack;
                    let vib = 1.0 + 0.0025 * (TAU * 0.3 * t + ni as f32).sin();
                    let ph = f * vib * t;
                    let body = synth::sine(ph) * 0.62 + synth::saw(ph) * 0.22 + synth::sine(ph * 2.0) * 0.10;
                    let w = body * env * amp;
                    raw[idx * 2 + c] += w;
                }
            }
            // soft lowpass character via averaged neighbour smoothing done after? keep body warm by using fewer highs
        }
        // arpeggio / bells
        if !night {
            let scale = [523.25f32, 587.33, 659.25, 783.99, 880.00, 1046.50, 880.00, 783.99, 659.25, 587.33];
            let step = 0.625f32;
            let steps = (loop_secs / step) as usize;
            for s in 0..steps {
                if s % 2 == 1 && (s / 2) % 3 == 2 {
                    continue;
                }
                let hz = scale[s % scale.len()] * detune;
                let pan = if s % 2 == 0 { -0.3 } else { 0.3 };
                let at = s as f32 * step + 0.02;
                let start = (at * SR as f32) as usize;
                let n = (0.5 * SR as f32) as usize;
                for i in 0..n {
                    let idx = start + i;
                    if idx >= frames {
                        break;
                    }
                    let t = i as f32 / SR as f32;
                    let env = synth::env_ad(t, 0.008, 0.16);
                    let v = synth::sine(hz * t) * env * 0.085;
                    let gain = if c == 0 {
                        if pan <= 0.0 { 1.0 } else { 0.35 }
                    } else {
                        if pan > 0.0 { 1.0 } else { 0.35 }
                    };
                    raw[idx * 2 + c] += v * gain;
                }
            }
        } else {
            // sparse bells
            let bells = [440.0f32, 523.25, 392.0, 329.63, 440.0, 587.33, 392.0, 261.63];
            let step = 1.25f32;
            let steps = (loop_secs / step) as usize;
            for s in 0..steps {
                if s % 3 == 2 {
                    continue;
                }
                let hz = bells[s % bells.len()] * detune;
                let at = s as f32 * step + 0.1;
                let start = (at * SR as f32) as usize;
                let n = (0.9 * SR as f32) as usize;
                for i in 0..n {
                    let idx = start + i;
                    if idx >= frames {
                        break;
                    }
                    let t = i as f32 / SR as f32;
                    let env = synth::env_ad(t, 0.004, 0.3);
                    let v = (synth::sine(hz * t) + 0.25 * synth::sine(hz * 2.0 * t)) * env * 0.07;
                    let (gl, gr) = if c == 0 { (1.0, 0.5) } else { (0.5, 1.0) };
                    raw[idx * 2 + c] += v * if c == 0 { gl } else { gr };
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
