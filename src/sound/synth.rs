// Pure DSP primitives and a tiny WAV encoder. No I/O here.

pub const SR: u32 = 44_100;

/// xorshift64* generator, deterministic across platforms.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545F4914F6CDD1D) >> 32) as u32
    }

    pub fn f32(&mut self) -> f32 {
        (self.next_u32() as f32) / 4_294_967_296.0
    }

    pub fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }
}

/// Attack-then-exponential-decay envelope. `attack` and `decay` in seconds.
pub fn env_ad(t: f32, attack: f32, decay: f32) -> f32 {
    if t < 0.0 {
        return 0.0;
    }
    let attack = attack.max(0.0002);
    if t < attack {
        t / attack
    } else {
        (-(t - attack) / decay.max(0.0002)).exp()
    }
}

pub fn sine(phase: f32) -> f32 {
    (phase * std::f32::consts::TAU).sin()
}

/// Naive saw from a phase in turns (0..1).
pub fn saw(phase: f32) -> f32 {
    let p = phase - phase.floor();
    2.0 * p - 1.0
}

pub fn square(phase: f32) -> f32 {
    let p = phase - phase.floor();
    if p < 0.5 { 1.0 } else { -1.0 }
}

fn coeff(cutoff_hz: f32, sr: u32) -> f32 {
    let fc = cutoff_hz.clamp(5.0, sr as f32 * 0.45);
    1.0 - (-std::f32::consts::TAU * fc / sr as f32).exp()
}

/// One-pole low-pass in place.
pub fn lowpass(samples: &mut [f32], cutoff_hz: f32, sr: u32) {
    let a = coeff(cutoff_hz, sr);
    let mut y = 0.0f32;
    for x in samples.iter_mut() {
        y += a * (*x - y);
        *x = y;
    }
}

/// One-pole high-pass in place (true DC blocker: unity gain well above the cutoff).
pub fn highpass(samples: &mut [f32], cutoff_hz: f32, sr: u32) {
    let fc = cutoff_hz.clamp(5.0, sr as f32 * 0.45);
    let rc = 1.0 / (std::f32::consts::TAU * fc);
    let dt = 1.0 / sr as f32;
    let alpha = rc / (rc + dt);
    let mut y = 0.0f32;
    let mut px = 0.0f32;
    for x in samples.iter_mut() {
        let cur = *x;
        y = alpha * (y + cur - px);
        px = cur;
        *x = y;
    }
}

/// Scale samples so the absolute peak equals `peak` (silence stays silence).
pub fn soft_limit(samples: &mut [f32], peak: f32) {
    let mut mx = 0.0f32;
    for &s in samples.iter() {
        let a = s.abs();
        if a.is_finite() && a > mx {
            mx = a;
        }
    }
    if mx < 1e-9 || !peak.is_finite() || peak <= 0.0 {
        return;
    }
    let g = peak / mx;
    for s in samples.iter_mut() {
        *s = if s.is_finite() { *s * g } else { 0.0 };
    }
}

/// Soft-clipping curve used by the mixer output: transparent near zero, asymptote at ±1.
pub fn soft_clip(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    x.tanh()
}

/// Interleaved stereo f32 -> 16-bit PCM WAV bytes (44.1 kHz or whatever `sr` is given).
pub fn wav_pcm16_stereo(samples: &[f32], sr: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data_len as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_len).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&2u16.to_le_bytes()); // channels
    out.extend_from_slice(&sr.to_le_bytes());
    out.extend_from_slice(&(sr * 4).to_le_bytes()); // byte rate
    out.extend_from_slice(&4u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    for &s in samples {
        let v = if s.is_finite() { s.clamp(-1.0, 1.0) } else { 0.0 };
        let q = (v * 32767.0).round() as i16;
        out.extend_from_slice(&q.to_le_bytes());
    }
    out
}

/// Non-empty, all finite, peak <= 1.0.
pub fn is_sane(samples: &[f32]) -> bool {
    !samples.is_empty()
        && samples.iter().all(|s| s.is_finite() && s.abs() <= 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_is_deterministic_and_bounded() {
        let mut a = Rng::new(12345);
        let mut b = Rng::new(12345);
        for _ in 0..1000 {
            let x = a.f32();
            let y = b.f32();
            assert_eq!(x, y);
            assert!((0.0..1.0).contains(&x));
        }
        let mut c = Rng::new(999);
        let d: Vec<f32> = (0..10).map(|_| c.f32()).collect();
        assert!(d.windows(2).any(|w| w[0] != w[1]));
    }

    #[test]
    fn env_strategy_peaks_and_decays() {
        assert_eq!(env_ad(-1.0, 0.01, 0.1), 0.0);
        let peak_at = env_ad(0.01, 0.01, 0.1);
        assert!(peak_at > 0.99);
        assert!(env_ad(0.05, 0.01, 0.1) < peak_at);
        assert!(env_ad(1.0, 0.01, 0.1) < env_ad(0.05, 0.01, 0.1));
        assert!(env_ad(1.0, 0.01, 0.1) > 0.0);
    }

    #[test]
    fn lowpass_removes_highs_and_highpass_removes_lows() {
        let rms = |s: &[f32]| (s.iter().map(|x| x * x).sum::<f32>() / s.len() as f32).sqrt();
        let tone = |hz: f32| -> Vec<f32> {
            (0..4410).map(|i| sine(hz * i as f32 / SR as f32)).collect()
        };
        // lowpass must pass a 100 Hz tone and strongly attenuate an 8 kHz tone
        let mut low = tone(100.0);
        let low_ref = rms(&low);
        lowpass(&mut low, 200.0, SR);
        assert!(rms(&low) > low_ref * 0.5);
        let mut high = tone(8000.0);
        let high_ref = rms(&high);
        lowpass(&mut high, 200.0, SR);
        assert!(rms(&high) < high_ref * 0.2);
        // highpass is the mirror: kills 100 Hz, passes 8 kHz
        let mut hp_low = tone(100.0);
        highpass(&mut hp_low, 4000.0, SR);
        assert!(rms(&hp_low) < low_ref * 0.2);
        let mut hp_high = tone(8000.0);
        highpass(&mut hp_high, 4000.0, SR);
        assert!(rms(&hp_high) > high_ref * 0.6);
        // a 1 kHz tone is barely touched by a 400 Hz high-pass (unity passband gain)
        let mut mid = tone(1000.0);
        let mid_ref = rms(&mid);
        highpass(&mut mid, 400.0, SR);
        assert!(rms(&mid) > mid_ref * 0.85, "high-pass ate its passband: {:.2} of {:.2}", rms(&mid), mid_ref);
    }

    #[test]
    fn soft_limit_normalizes_and_survives_silence() {
        let mut s = vec![0.5, -2.0, 1.0];
        soft_limit(&mut s, 0.9);
        let mx = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!((mx - 0.9).abs() < 1e-5);
        let mut zeros = vec![0.0; 32];
        soft_limit(&mut zeros, 0.9);
        assert!(zeros.iter().all(|&v| v == 0.0));
    }

    #[test]
    fn soft_clip_is_bounded_and_transparent_near_zero() {
        assert!((soft_clip(0.01) - 0.01).abs() < 1e-4);
        assert!(soft_clip(100.0).abs() <= 1.0);
        assert!(soft_clip(-100.0).abs() <= 1.0);
        assert_eq!(soft_clip(f32::NAN), 0.0);
        for i in 0..200 {
            let x = (i as f32 - 100.0) / 10.0;
            assert!(soft_clip(x).abs() <= 1.0);
        }
    }

    #[test]
    fn wav_header_and_payload_are_valid() {
        let samples = vec![0.0, 0.5, -0.5, 1.0];
        let bytes = wav_pcm16_stereo(&samples, SR);
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        assert_eq!(&bytes[12..16], b"fmt ");
        assert_eq!(&bytes[36..40], b"data");
        let data_len = u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]);
        assert_eq!(data_len as usize, samples.len() * 2);
        assert_eq!(bytes.len(), 44 + samples.len() * 2);
        assert_eq!(u16::from_le_bytes([bytes[20], bytes[21]]), 1); // PCM
        assert_eq!(u16::from_le_bytes([bytes[22], bytes[23]]), 2); // stereo
        assert_eq!(u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]), SR);
        assert_eq!(u16::from_le_bytes([bytes[34], bytes[35]]), 16);
    }

    #[test]
    fn is_sane_rejects_bad_buffers() {
        assert!(!is_sane(&[]));
        assert!(!is_sane(&[0.0, f32::NAN]));
        assert!(!is_sane(&[1.5]));
        assert!(is_sane(&[0.0, 0.5, -1.0]));
    }
}
