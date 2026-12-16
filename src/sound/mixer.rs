// Pure stereo mixer: SFX voices, spatial attenuation/pan, loop crossfades, volume groups.
// No device, no threads — everything is testable with plain buffers.

use std::sync::Arc;

use glam::Vec3;

use super::bank::Clip;
use super::events::{LoopKind, Volumes};
use super::synth::soft_clip;

pub const MAX_VOICES: usize = 24;
pub const MAX_DIST: f32 = 40.0;
const FADE_SECS: f32 = 0.5;

/// Stereo gains (left, right) for a world-positioned source relative to the listener.
/// Attenuates quadratically to zero at `MAX_DIST`, pans by the source direction projected on
/// the listener's right vector.
pub fn spatial_gains(pos: Vec3, listener: Vec3, right: Vec3) -> (f32, f32) {
    let dvec = pos - listener;
    let d = dvec.length();
    if d >= MAX_DIST || !d.is_finite() {
        return (0.0, 0.0);
    }
    let a = (1.0 - d / MAX_DIST).powi(2);
    let rl = right.length();
    let p = if d > 1e-3 && rl > 1e-6 {
        (dvec.dot(right) / (d * rl)).clamp(-1.0, 1.0)
    } else {
        0.0
    };
    let pan = p * 0.8;
    let left = a * (1.0 - pan.max(0.0));
    let right_g = a * (1.0 + pan.min(0.0));
    (left, right_g)
}

fn clip_frames(clip: &Clip) -> usize {
    let ch = clip.channels.max(1) as usize;
    clip.data.len() / ch
}

fn read_frame(clip: &Clip, i0: usize, i1: usize, frac: f32) -> (f32, f32) {
    let ch = clip.channels.max(1) as usize;
    if ch == 1 {
        let a = clip.data[i0];
        let b = clip.data[i1];
        let s = a + (b - a) * frac;
        (s, s)
    } else {
        let a0 = clip.data[i0 * 2];
        let a1 = clip.data[i0 * 2 + 1];
        let b0 = clip.data[i1 * 2];
        let b1 = clip.data[i1 * 2 + 1];
        (a0 + (b0 - a0) * frac, a1 + (b1 - a1) * frac)
    }
}

struct Voice {
    clip: Arc<Clip>,
    pos: f64,
    step: f64,
    frames: usize,
    gain_l: f32,
    gain_r: f32,
    finished: bool,
}

impl Voice {
    fn new(clip: Arc<Clip>, pos: Option<Vec3>, listener: Vec3, right: Vec3, gain: f32, mixer_rate: u32) -> Self {
        let (gl, gr) = match pos {
            Some(p) => spatial_gains(p, listener, right),
            None => (1.0, 1.0),
        };
        let frames = clip_frames(&clip);
        Self {
            step: clip.sample_rate as f64 / mixer_rate.max(1) as f64,
            frames,
            clip,
            pos: 0.0,
            gain_l: gl * gain,
            gain_r: gr * gain,
            finished: frames == 0,
        }
    }

    fn sample(&self) -> (f32, f32) {
        if self.frames == 0 || self.pos >= self.frames as f64 {
            return (0.0, 0.0);
        }
        let i0 = self.pos.floor() as usize;
        if i0 >= self.frames {
            return (0.0, 0.0);
        }
        let frac = (self.pos - i0 as f64) as f32;
        let i1 = (i0 + 1).min(self.frames - 1);
        let (sl, sr) = read_frame(&self.clip, i0, i1, frac);
        (sl * self.gain_l, sr * self.gain_r)
    }

    fn effective_gain(&self) -> f32 {
        self.gain_l.abs() + self.gain_r.abs()
    }
}

struct LoopSlot {
    kind: LoopKind,
    clip: Arc<Clip>,
    pos: f64,
    step: f64,
    frames: usize,
    gain: f32,
    target: f32,
}

impl LoopSlot {
    fn sample(&self) -> (f32, f32) {
        if self.frames == 0 {
            return (0.0, 0.0);
        }
        let i0 = (self.pos.floor() as usize) % self.frames;
        let frac = (self.pos - self.pos.floor()) as f32;
        let i1 = (i0 + 1) % self.frames;
        read_frame(&self.clip, i0, i1, frac)
    }

    fn advance(&mut self) {
        if self.frames == 0 {
            return;
        }
        self.pos += self.step;
        if self.pos >= self.frames as f64 {
            self.pos %= self.frames as f64;
        }
    }
}

pub struct Mixer {
    sample_rate: u32,
    volumes: Volumes,
    listener_pos: Vec3,
    listener_right: Vec3,
    voices: Vec<Voice>,
    loops: Vec<LoopSlot>,
}

impl Mixer {
    pub fn new(sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.max(1),
            volumes: Volumes::default(),
            listener_pos: Vec3::ZERO,
            listener_right: Vec3::X,
            voices: Vec::new(),
            loops: Vec::new(),
        }
    }

    pub fn set_volumes(&mut self, v: Volumes) {
        let c = |x: f32| if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 };
        self.volumes = Volumes { master: c(v.master), sfx: c(v.sfx), music: c(v.music), muted: v.muted };
    }

    pub fn volumes(&self) -> Volumes {
        self.volumes
    }

    pub fn set_listener(&mut self, pos: Vec3, right: Vec3) {
        self.listener_pos = pos;
        self.listener_right = right;
    }

    pub fn trigger(&mut self, clip: Arc<Clip>, pos: Option<Vec3>, gain: f32) {
        if !gain.is_finite() || gain <= 0.0 {
            return;
        }
        let voice = Voice::new(clip, pos, self.listener_pos, self.listener_right, gain, self.sample_rate);
        if voice.finished {
            return;
        }
        if self.voices.len() >= MAX_VOICES {
            // drop the quietest existing voice; if the new one is even quieter, skip it
            let mut min_i = 0usize;
            let mut min_g = f32::INFINITY;
            for (i, v) in self.voices.iter().enumerate() {
                let g = v.effective_gain();
                if g < min_g {
                    min_g = g;
                    min_i = i;
                }
            }
            if voice.effective_gain() <= min_g {
                return;
            }
            self.voices.remove(min_i);
        }
        self.voices.push(voice);
    }

    /// Set a loop's clip and target gain. `None` (or gain <= 0) fades the loop out.
    pub fn set_loop(&mut self, kind: LoopKind, clip: Option<Arc<Clip>>, gain: f32) {
        let gain = if gain.is_finite() { gain.clamp(0.0, 1.0) } else { 0.0 };
        if let Some(slot) = self.loops.iter_mut().find(|s| s.kind == kind) {
            let has_clip = clip.is_some();
            if let Some(c) = clip {
                let frames = clip_frames(&c);
                if frames == 0 {
                    slot.target = 0.0;
                    return;
                }
                if !Arc::ptr_eq(&slot.clip, &c) {
                    slot.step = c.sample_rate as f64 / self.sample_rate.max(1) as f64;
                    slot.frames = frames;
                    slot.pos = 0.0;
                    slot.clip = c;
                }
            }
            slot.target = if has_clip { gain } else { 0.0 };
            return;
        }
        let Some(c) = clip else { return };
        if gain <= 0.0 {
            return;
        }
        let frames = clip_frames(&c);
        if frames == 0 {
            return;
        }
        self.loops.push(LoopSlot {
            kind,
            step: c.sample_rate as f64 / self.sample_rate.max(1) as f64,
            frames,
            clip: c,
            pos: 0.0,
            gain: 0.0,
            target: gain,
        });
    }

    pub fn active_voices(&self) -> usize {
        self.voices.len()
    }

    pub fn active_loops(&self) -> usize {
        self.loops.len()
    }

    /// Loop current gain for tests/diagnostics.
    pub fn loop_gain(&self, kind: LoopKind) -> f32 {
        self.loops.iter().find(|s| s.kind == kind).map_or(0.0, |s| s.gain)
    }

    /// Overwrite `out` (interleaved stereo f32) with the next block of mixed audio.
    pub fn mix(&mut self, out: &mut [f32]) {
        let frames = out.len() / 2;
        if frames == 0 {
            return;
        }
        let v = self.volumes;
        let sfx_scale = if v.muted { 0.0 } else { v.master * v.sfx };
        let music_scale = if v.muted { 0.0 } else { v.master * v.music };
        let fade_step = 1.0 / (FADE_SECS * self.sample_rate as f32);
        for f in 0..frames {
            let mut l = 0.0f32;
            let mut r = 0.0f32;
            for voice in self.voices.iter_mut() {
                let (vl, vr) = voice.sample();
                l += vl * sfx_scale;
                r += vr * sfx_scale;
                voice.pos += voice.step;
                if voice.pos >= voice.frames as f64 {
                    voice.finished = true;
                }
            }
            for slot in self.loops.iter_mut() {
                if slot.gain < slot.target {
                    slot.gain = (slot.gain + fade_step).min(slot.target);
                } else if slot.gain > slot.target {
                    slot.gain = (slot.gain - fade_step).max(slot.target);
                }
                let (sl, sr) = slot.sample();
                let scale = if slot.kind.is_music() { music_scale } else { sfx_scale } * slot.gain;
                l += sl * scale;
                r += sr * scale;
                slot.advance();
            }
            out[f * 2] = soft_clip(l);
            out[f * 2 + 1] = soft_clip(r);
        }
        self.voices.retain(|v| !v.finished);
        self.loops.retain(|s| s.target > 0.0 || s.gain > 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mono(vals: Vec<f32>, rate: u32) -> Arc<Clip> {
        Arc::new(Clip { data: vals.into(), channels: 1, sample_rate: rate, looped: false })
    }

    fn stereo(vals: Vec<f32>, rate: u32, looped: bool) -> Arc<Clip> {
        Arc::new(Clip { data: vals.into(), channels: 2, sample_rate: rate, looped })
    }

    fn render(m: &mut Mixer, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; frames * 2];
        m.mix(&mut out);
        out
    }

    fn peak(buf: &[f32]) -> f32 {
        buf.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    #[test]
    fn spatial_gains_center_left_right_far() {
        let listener = Vec3::ZERO;
        let right = Vec3::X;
        let (cl, cr) = spatial_gains(Vec3::new(0.0, 0.0, -5.0), listener, right);
        assert!((cl - cr).abs() < 1e-6, "source straight ahead must be centered");
        assert!(cl > 0.0 && cl < 1.0);
        let (rl, rr) = spatial_gains(Vec3::new(10.0, 0.0, 0.0), listener, right);
        assert!(rr > rl, "source on the right must be louder on the right");
        let (ll, lr) = spatial_gains(Vec3::new(-10.0, 0.0, 0.0), listener, right);
        assert!(ll > lr, "source on the left must be louder on the left");
        let (near, _) = spatial_gains(Vec3::new(0.0, 0.0, -2.0), listener, right);
        let (far, _) = spatial_gains(Vec3::new(0.0, 0.0, -20.0), listener, right);
        assert!(near > far);
        assert_eq!(spatial_gains(Vec3::new(0.0, 0.0, -40.0), listener, right), (0.0, 0.0));
        assert_eq!(spatial_gains(Vec3::new(100.0, 0.0, 0.0), listener, right), (0.0, 0.0));
    }

    #[test]
    fn mono_voice_plays_ends_and_frees() {
        let mut m = Mixer::new(44100);
        m.set_volumes(Volumes { master: 1.0, sfx: 1.0, music: 0.0, muted: false });
        m.trigger(mono(vec![0.5; 100], 44100), None, 1.0);
        assert_eq!(m.active_voices(), 1);
        let first = render(&mut m, 50);
        assert!(peak(&first) > 0.2);
        let _ = render(&mut m, 60);
        assert_eq!(m.active_voices(), 0, "voice must free itself after the clip ends");
        let tail = render(&mut m, 16);
        assert_eq!(peak(&tail), 0.0);
    }

    #[test]
    fn resampling_preserves_clip_duration() {
        // 0.1 s clip at 44.1k rendered in a 48k mixer: finished after ~4800 frames (0.1 s)
        let mut m = Mixer::new(48000);
        m.set_volumes(Volumes { master: 1.0, sfx: 1.0, music: 0.0, muted: false });
        m.trigger(mono(vec![0.3; 4410], 44100), None, 1.0);
        let mut frames_used = 0usize;
        while m.active_voices() > 0 && frames_used < 10000 {
            let _ = render(&mut m, 100);
            frames_used += 100;
        }
        assert!((frames_used as i32 - 4800).abs() <= 100, "clip lasted {} frames at 48k", frames_used);
    }

    #[test]
    fn volume_groups_and_mute_scale_correctly() {
        let clip = || mono(vec![0.8; 200], 44100);
        // sfx only
        let mut m = Mixer::new(44100);
        m.set_volumes(Volumes { master: 1.0, sfx: 1.0, music: 0.0, muted: false });
        m.trigger(clip(), None, 1.0);
        let loud = peak(&render(&mut m, 20));
        let mut m2 = Mixer::new(44100);
        m2.set_volumes(Volumes { master: 0.5, sfx: 1.0, music: 0.0, muted: false });
        m2.trigger(clip(), None, 1.0);
        let half = peak(&render(&mut m2, 20));
        assert!(half < loud * 0.7 && half > loud * 0.3, "master volume should scale output ({loud} vs {half})");
        // muted → silence but voice still finishes
        let mut m3 = Mixer::new(44100);
        m3.set_volumes(Volumes { master: 1.0, sfx: 1.0, music: 0.0, muted: true });
        m3.trigger(clip(), None, 1.0);
        let silent = render(&mut m3, 20);
        assert_eq!(peak(&silent), 0.0);
        let _ = render(&mut m3, 220);
        assert_eq!(m3.active_voices(), 0);
        // music loop responds to the music slider, not sfx
        let loop_clip = || stereo(vec![0.4; 400], 44100, true);
        let mut m4 = Mixer::new(44100);
        m4.set_volumes(Volumes { master: 1.0, sfx: 0.0, music: 1.0, muted: false });
        m4.set_loop(LoopKind::MusicDay, Some(loop_clip()), 1.0);
        let _ = render(&mut m4, 5000);
        let out = render(&mut m4, 5000);
        assert!(peak(&out) > 0.05, "music slider drives music loops");
        let mut m5 = Mixer::new(44100);
        m5.set_volumes(Volumes { master: 1.0, sfx: 1.0, music: 0.0, muted: false });
        m5.set_loop(LoopKind::MusicDay, Some(loop_clip()), 1.0);
        let _ = render(&mut m5, 5000);
        assert_eq!(peak(&render(&mut m5, 5000)), 0.0, "zero music volume silences the music loop");
    }

    #[test]
    fn loop_fades_in_wraps_and_fades_out() {
        let mut m = Mixer::new(44100);
        m.set_volumes(Volumes { master: 1.0, sfx: 1.0, music: 1.0, muted: false });
        // 200-frame loop of a ramp so wrapping is detectable
        let data: Vec<f32> = (0..200).flat_map(|i| [i as f32 / 200.0, i as f32 / 200.0]).collect();
        m.set_loop(LoopKind::Wind, Some(stereo(data, 44100, true)), 1.0);
        assert_eq!(m.active_loops(), 1);
        // fade-in takes 0.5 s; halfway the gain should be partial
        let _ = render(&mut m, 4410);
        let g_half = m.loop_gain(LoopKind::Wind);
        assert!((0.15..0.4).contains(&g_half), "halfway fade gain was {}", g_half);
        let _ = render(&mut m, 22000);
        assert!((m.loop_gain(LoopKind::Wind) - 1.0).abs() < 1e-4);
        // still playing after several loop lengths
        let out = render(&mut m, 1000);
        assert!(peak(&out) > 0.01);
        assert_eq!(m.active_loops(), 1);
        // fade out
        m.set_loop(LoopKind::Wind, None, 0.0);
        let _ = render(&mut m, 23000);
        assert_eq!(m.active_loops(), 0, "faded-out loop must free its slot");
        assert_eq!(peak(&render(&mut m, 64)), 0.0);
    }

    #[test]
    fn voice_pool_is_capped() {
        let mut m = Mixer::new(44100);
        m.set_volumes(Volumes { master: 1.0, sfx: 1.0, music: 0.0, muted: false });
        for i in 0..40 {
            m.trigger(mono(vec![0.05; 500], 44100), None, 0.1 + i as f32 * 0.001);
        }
        assert_eq!(m.active_voices(), MAX_VOICES);
        let out = render(&mut m, 30);
        assert!(peak(&out) <= 1.0);
        // a very quiet new voice must not evict louder ones
        let before = m.active_voices();
        m.trigger(mono(vec![0.05; 500], 44100), None, 0.0001);
        assert_eq!(m.active_voices(), before);
    }

    #[test]
    fn mix_overwrites_and_stays_bounded() {
        let mut m = Mixer::new(44100);
        m.set_volumes(Volumes { master: 1.0, sfx: 1.0, music: 0.0, muted: false });
        for _ in 0..24 {
            m.trigger(mono(vec![0.9; 300], 44100), None, 1.0);
        }
        let mut out = vec![9.0f32; 200];
        m.mix(&mut out);
        for &s in &out {
            assert!(s.abs() <= 1.0, "mix must overwrite and stay bounded, got {}", s);
        }
        assert!(peak(&out) > 0.1);
        // zero-length buffer is a no-op
        let before = m.active_voices();
        m.mix(&mut []);
        assert_eq!(m.active_voices(), before);
    }

    #[test]
    fn empty_clip_and_zero_gain_are_ignored() {
        let mut m = Mixer::new(44100);
        m.trigger(mono(vec![], 44100), None, 1.0);
        m.trigger(mono(vec![0.5; 10], 44100), None, 0.0);
        m.trigger(mono(vec![0.5; 10], 44100), None, f32::NAN);
        assert_eq!(m.active_voices(), 0);
        m.set_listener(Vec3::ZERO, Vec3::X);
    }
}
