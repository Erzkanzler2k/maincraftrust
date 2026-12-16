// User volume preferences persisted in settings.txt (same directory convention as character.txt).

use super::events::Volumes;

pub const SETTINGS_FILE: &str = "settings.txt";

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SoundSettings {
    pub master: f32,
    pub sfx: f32,
    pub music: f32,
    pub muted: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum VolumeChannel {
    Master,
    Sfx,
    Music,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self { master: 0.8, sfx: 0.85, music: 0.6, muted: false }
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
                _ => {}
            }
        }
        s
    }

    pub fn to_text(&self) -> String {
        format!(
            "master={:.2}\nsfx={:.2}\nmusic={:.2}\nmuted={}\n",
            self.master,
            self.sfx,
            self.music,
            if self.muted { 1 } else { 0 }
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
