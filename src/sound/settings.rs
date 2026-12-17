// User volume preferences persisted in settings.txt (same directory convention as character.txt).

use super::events::Volumes;

pub const SETTINGS_FILE: &str = "settings.txt";

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SoundSettings {
    pub master: f32,
    pub sfx: f32,
    pub music: f32,
    pub muted: bool,
    /// graphics: MSAA sample count (1/2/4), applied on the next launch
    pub msaa: u32,
    /// graphics: chunk render distance (2..=12), applied immediately
    pub rd: i32,
    /// graphics preset 0..5: potato, ultra low, low, medium, high, ultra
    pub preset: u8,
    /// internal resolution scale 0.4..=1.0 (live)
    pub render_scale: f32,
    /// sun shadow map toggle (live)
    pub shadows: bool,
    /// particle budget percentage 0..=100 (live)
    pub particles: u8,
    /// frame limiter: 0 = unlimited/vsync, else 24..=240 fps
    pub fps_limit: u16,
    /// automatically lower the preset when FPS stays low
    pub auto_perf: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VolumeChannel {
    Master,
    Sfx,
    Music,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            master: 0.8, sfx: 0.85, music: 0.6, muted: false, msaa: 2, rd: 7,
            preset: 3, render_scale: 1.0, shadows: true, particles: 100, fps_limit: 0, auto_perf: false,
        }
    }
}

fn clean(v: f32) -> f32 {
    if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }
}

impl SoundSettings {
    pub fn volumes(&self) -> Volumes {
        Volumes { master: self.master, sfx: self.sfx, music: self.music, muted: self.muted }
    }

    pub fn set(&mut self, which: VolumeChannel, v: f32) {
        let v = clean(v);
        match which {
            VolumeChannel::Master => self.master = v,
            VolumeChannel::Sfx => self.sfx = v,
            VolumeChannel::Music => self.music = v,
        }
    }

    pub fn get(&self, which: VolumeChannel) -> f32 {
        match which {
            VolumeChannel::Master => self.master,
            VolumeChannel::Sfx => self.sfx,
            VolumeChannel::Music => self.music,
        }
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
    }

    pub fn graphics_msaa(&self) -> u32 {
        match self.msaa {
            1 => 1,
            4 => 4,
            _ => 2,
        }
    }

    pub fn graphics_rd(&self) -> i32 {
        self.rd.clamp(2, 12)
    }

    pub fn graphics_scale(&self) -> f32 {
        if self.render_scale.is_finite() { self.render_scale.clamp(0.4, 1.0) } else { 1.0 }
    }

    pub fn graphics_particles(&self) -> u8 {
        self.particles.min(100)
    }

    pub fn graphics_shadows(&self) -> bool {
        self.shadows
    }

    pub fn graphics_fps_limit(&self) -> u16 {
        if self.fps_limit < 24 { 0 } else { self.fps_limit.min(1000) }
    }

    pub const PRESETS: [&'static str; 6] = ["POTATO (2005)", "ULTRA LOW", "LOW", "MEDIUM", "HIGH", "ULTRA"];

    pub fn preset_name(&self) -> &'static str {
        Self::PRESETS[(self.preset as usize).min(5)]
    }

    /// Apply a complete graphics preset (also persisted).
    pub fn apply_preset(&mut self, p: u8) {
        self.preset = p.min(5);
        let (rd, scale, msaa, shadows, particles, fps, auto) = match self.preset {
            0 => (3, 0.50, 1, false, 20, 0, true),
            1 => (4, 0.67, 1, false, 40, 0, true),
            2 => (5, 0.80, 1, true, 60, 60, false),
            3 => (7, 1.00, 2, true, 100, 0, false),
            4 => (9, 1.00, 2, true, 100, 0, false),
            _ => (12, 1.00, 4, true, 100, 0, false),
        };
        self.rd = rd;
        self.render_scale = scale;
        self.msaa = msaa;
        self.shadows = shadows;
        self.particles = particles;
        self.fps_limit = fps;
        self.auto_perf = auto;
    }

    /// Apply only the live-tunable values from the current preset again (after manual tweak).
    pub fn cycle_preset(&mut self, dir: i32) {
        let p = (self.preset as i32 + dir).clamp(0, 5) as u8;
        self.apply_preset(p);
    }

    /// Set graphics options (clamped). MSAA is applied on the next launch.
    pub fn set_graphics(&mut self, msaa: u32, rd: i32) {
        self.msaa = match msaa {
            1 => 1,
            4 => 4,
            _ => 2,
        };
        self.rd = rd.clamp(2, 12);
    }

    /// Parse a settings file body. Unknown keys, garbage lines and out-of-range values are
    /// sanitized; anything missing keeps the default.
    pub fn from_text(text: &str) -> Self {
        let mut s = Self::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let k = k.trim().to_ascii_lowercase();
            let v = v.trim();
            match k.as_str() {
                "master" => {
                    if let Ok(x) = v.parse::<f32>() {
                        s.master = clean(x);
                    }
                }
                "sfx" => {
                    if let Ok(x) = v.parse::<f32>() {
                        s.sfx = clean(x);
                    }
                }
                "music" => {
                    if let Ok(x) = v.parse::<f32>() {
                        s.music = clean(x);
                    }
                }
                "muted" => match v.to_ascii_lowercase().as_str() {
                    "1" | "true" | "yes" | "on" => s.muted = true,
                    "0" | "false" | "no" | "off" => s.muted = false,
                    _ => {}
                },
                "msaa" => {
                    if let Ok(x) = v.parse::<u32>() {
                        s.msaa = match x {
                            1 => 1,
                            4 => 4,
                            _ => 2,
                        };
                    }
                }
                "rd" => {
                    if let Ok(x) = v.parse::<i32>() {
                        s.rd = x.clamp(2, 12);
                    }
                }
                "preset" => {
                    if let Ok(x) = v.parse::<i32>() {
                        s.preset = x.clamp(0, 5) as u8;
                    }
                }
                "scale" => {
                    if let Ok(x) = v.parse::<f32>() {
                        s.render_scale = x.clamp(0.4, 1.0);
                    }
                }
                "shadows" => s.shadows = !matches!(v.to_ascii_lowercase().as_str(), "0" | "false" | "off" | "no"),
                "particles" => {
                    if let Ok(x) = v.parse::<u32>() {
                        s.particles = x.min(100) as u8;
                    }
                }
                "fps_limit" => {
                    if let Ok(x) = v.parse::<u16>() {
                        s.fps_limit = if x < 24 { 0 } else { x.min(1000) };
                    }
                }
                "auto_perf" => s.auto_perf = !matches!(v.to_ascii_lowercase().as_str(), "0" | "false" | "off" | "no"),
                _ => {}
            }
        }
        // migration: older builds capped POTATO/ULTRA LOW at 30/60 FPS by accident
        if s.preset <= 1 && (s.fps_limit == 30 || s.fps_limit == 60) && s.auto_perf {
            s.fps_limit = 0;
        }
        s
    }

    pub fn to_text(&self) -> String {
        format!(
            "master={:.2}\nsfx={:.2}\nmusic={:.2}\nmuted={}\nmsaa={}\nrd={}\npreset={}\nscale={:.2}\nshadows={}\nparticles={}\nfps_limit={}\nauto_perf={}\n",
            self.master,
            self.sfx,
            self.music,
            if self.muted { 1 } else { 0 },
            self.graphics_msaa(),
            self.graphics_rd(),
            self.preset,
            self.graphics_scale(),
            if self.shadows { 1 } else { 0 },
            self.graphics_particles(),
            self.graphics_fps_limit(),
            if self.auto_perf { 1 } else { 0 }
        )
    }

    pub fn load(path: &str) -> SoundSettings {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::from_text(&text),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, path: &str) {
        let _ = std::fs::write(path, self.to_text());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_in_range_and_not_muted() {
        let s = SoundSettings::default();
        assert!((0.0..=1.0).contains(&s.master));
        assert!((0.0..=1.0).contains(&s.sfx));
        assert!((0.0..=1.0).contains(&s.music));
        assert!(!s.muted);
    }

    #[test]
    fn text_roundtrip_preserves_values() {
        let mut s = SoundSettings::default();
        s.set(VolumeChannel::Master, 0.42);
        s.set(VolumeChannel::Sfx, 0.17);
        s.set(VolumeChannel::Music, 1.0);
        s.toggle_mute();
        let back = SoundSettings::from_text(&s.to_text());
        assert!((back.master - 0.42).abs() < 0.005);
        assert!((back.sfx - 0.17).abs() < 0.005);
        assert!((back.music - 1.0).abs() < 0.005);
        assert!(back.muted);
    }

    #[test]
    fn set_clamps_and_rejects_nan() {
        let mut s = SoundSettings::default();
        s.set(VolumeChannel::Master, 2.0);
        assert_eq!(s.master, 1.0);
        s.set(VolumeChannel::Sfx, -3.0);
        assert_eq!(s.sfx, 0.0);
        s.set(VolumeChannel::Music, f32::NAN);
        assert_eq!(s.music, 0.0);
    }

    #[test]
    fn garbage_and_missing_keys_fall_back_safely() {
        let s = SoundSettings::from_text("nonsense line\nmaster=oops\nmusic=9.0\nunknown=1\nmuted=maybe\nequals\n=1\n");
        let d = SoundSettings::default();
        assert_eq!(s.master, d.master);
        assert_eq!(s.music, 1.0); // clamped, not rejected
        assert_eq!(s.sfx, d.sfx);
        assert_eq!(s.muted, d.muted);
        // missing file on disk -> defaults
        let missing = SoundSettings::load("/nonexistent/dir/never/settings.txt");
        assert_eq!(missing, d);
    }

    #[test]
    fn graphics_settings_roundtrip_and_clamp() {
        let mut s = SoundSettings::default();
        assert_eq!((s.graphics_msaa(), s.graphics_rd()), (2, 7));
        s.set_graphics(3, 50);
        assert_eq!((s.graphics_msaa(), s.graphics_rd()), (2, 12), "unsupported msaa snaps to 2, rd clamps");
        s.set_graphics(4, 5);
        let back = SoundSettings::from_text(&s.to_text());
        assert_eq!((back.graphics_msaa(), back.graphics_rd()), (4, 5));
        // old settings files without graphics keys keep the defaults
        let old = SoundSettings::from_text("master=0.5\nsfx=0.4\nmusic=0.3\nmuted=0\n");
        assert_eq!((old.graphics_msaa(), old.graphics_rd()), (2, 7));
        assert_eq!((old.master, old.sfx, old.music), (0.5, 0.4, 0.3));
    }

    #[test]
    fn graphics_presets_and_potato_settings_roundtrip() {
        let mut s = SoundSettings::default();
        s.apply_preset(0);
        assert_eq!((s.graphics_rd(), s.graphics_scale(), s.graphics_msaa(), s.graphics_shadows(), s.graphics_particles(), s.graphics_fps_limit()), (3, 0.5, 1, false, 20, 0));
        assert!(s.auto_perf);
        let back = SoundSettings::from_text(&s.to_text());
        assert_eq!(back.preset, 0);
        assert!((back.render_scale - 0.5).abs() < 0.01);
        assert!(!back.shadows && back.auto_perf && back.particles == 20 && back.fps_limit == 0);
        s.cycle_preset(1);
        assert_eq!(s.preset, 1);
        assert_eq!(s.graphics_rd(), 4);
        s.apply_preset(5);
        assert_eq!((s.graphics_rd(), s.graphics_msaa(), s.graphics_scale(), s.graphics_fps_limit()), (12, 4, 1.0, 0));
        // extreme values are clamped when parsed
        let cl = SoundSettings::from_text("preset=99\nscale=0.01\nparticles=500\nfps_limit=5\nshadows=off\n");
        assert!(cl.preset <= 5 && cl.render_scale >= 0.4 && cl.particles <= 100 && cl.fps_limit == 0 && !cl.shadows);
    }

    #[test]
    fn save_and_load_file_roundtrip() {
        let path = std::env::temp_dir().join(format!("mcr_settings_test_{}.txt", std::process::id()));
        let p = path.to_str().unwrap();
        let mut s = SoundSettings::default();
        s.set(VolumeChannel::Music, 0.33);
        s.toggle_mute();
        s.save(p);
        let back = SoundSettings::load(p);
        assert!((back.music - 0.33).abs() < 0.011);
        assert!(back.muted);
        let _ = std::fs::remove_file(&path);
    }
}
