// Sound vocabulary: every gameplay event that can make a noise, plus loop tracks and volumes.

use glam::Vec3;

use crate::mobs::MobKind;

/// One-shot sound events. Block ids use the `block` module constants.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sfx {
    BlockBreak(u8),
    BlockPlace(u8),
    Footstep(u8),
    MiningHit(u8),
    PlayerHurt,
    PlayerDeath,
    Eat,
    CraftFail,
    Pickup,
    ToolBreak,
    Splash,
    Swim,
    Land,
    UiClick,
    UiOpen,
    UiClose,
    Craft,
    OpenStation(u8),
    FurnaceDone,
    MobAmbient(MobKind),
    MobHurt(MobKind),
    MobDeath(MobKind),
    VillagerAmbient,
    VillagerHurt,
    VillagerDeath,
    LavaSizzle,
    FireCrackle,
    Thunder,
    BowShoot,
    ArrowHit,
    CreeperHiss,
    Explosion,
}

/// Continuous beds. Music and ambience loops are crossfaded by the mixer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LoopKind {
    Wind,
    Cave,
    Water,
    MusicMenu,
    MusicDay,
    MusicNight,
    MusicCave,
    Rain,
}

impl LoopKind {
    pub const ALL: [LoopKind; 8] = [
        LoopKind::Wind,
        LoopKind::Cave,
        LoopKind::Water,
        LoopKind::MusicMenu,
        LoopKind::MusicDay,
        LoopKind::MusicNight,
        LoopKind::MusicCave,
        LoopKind::Rain,
    ];

    /// Music beds follow the music slider; ambience beds follow the sfx slider.
    pub fn is_music(self) -> bool {
        matches!(self, LoopKind::MusicMenu | LoopKind::MusicDay | LoopKind::MusicNight | LoopKind::MusicCave)
    }

    pub fn index(self) -> usize {
        match self {
            LoopKind::Wind => 0,
            LoopKind::Cave => 1,
            LoopKind::Water => 2,
            LoopKind::MusicMenu => 3,
            LoopKind::MusicDay => 4,
            LoopKind::MusicNight => 5,
            LoopKind::MusicCave => 6,
            LoopKind::Rain => 7,
        }
    }
}

/// Top-level game mode (what the audio director should play).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Menu,
    Playing,
    Paused,
}

/// Volumes consumed by the mixer (already clamped 0..=1).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Volumes {
    pub master: f32,
    pub sfx: f32,
    pub music: f32,
    pub muted: bool,
}

impl Default for Volumes {
    fn default() -> Self {
        Self { master: 0.8, sfx: 0.85, music: 0.6, muted: false }
    }
}

/// Per-frame audio direction from the game.
#[derive(Clone, Copy, Debug)]
pub struct AudioEnv {
    pub mode: Mode,
    pub daylight: f32,
    pub listener_pos: Vec3,
    pub listener_right: Vec3,
    pub underground: bool,
    pub near_water: bool,
    pub in_water: bool,
    /// precipitation intensity 0..1 (rain/snow loop)
    pub precip: f32,
}

impl Default for AudioEnv {
    fn default() -> Self {
        Self {
            mode: Mode::Menu,
            daylight: 1.0,
            listener_pos: Vec3::ZERO,
            listener_right: Vec3::X,
            underground: false,
            near_water: false,
            in_water: false,
            precip: 0.0,
        }
    }
}
