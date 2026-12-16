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
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VolumeChannel {
    Master,
    Sfx,
    Music,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self { master: 0.8, sfx: 0.85, music: 0.6, muted: false, msaa: 2, rd: 7 }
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
                _ => {}
            }
        }
        s
    }

    pub fn to_text(&self) -> String {
        format!(
            "master={:.2}\nsfx={:.2}\nmusic={:.2}\nmuted={}\nmsaa={}\nrd={}\n",
            self.master,
            self.sfx,
            self.music,
            if self.muted { 1 } else { 0 },
            self.graphics_msaa(),
            self.graphics_rd()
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
