// Mobs: passive animals (pig, sheep, cow) and hostile zombies, with simple AI,
// AABB physics and box-model mesh building rendered through the terrain pipeline.

use glam::Vec3;
use crate::atlas::t;
use crate::block::{def, is_liquid, is_solid};
use crate::mesh::{Vertex, CORNERS, DIRS, FACE_SHADE, FLAT_UV, SIDE_UV, tile_uv};
use crate::noise::Rng;
use crate::player::{Player, PLAYER_HALF_WIDTH, PLAYER_HEIGHT};
use crate::world::World;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MobKind {
    Pig,
    Sheep,
    Cow,
    Zombie,
    Skeleton,
    Spider,
    Creeper,
    Bat,
    Piglin,
    WitherSkeleton,
    Wolf,
    IronGolem,
    Horse,
    Enderman,
    EnderDragon,
    Raider,
    AncientGolem,
    Scorpion,
    CrystalCrawler,
    IceWraith,
    CrystalWarden,
    FrostTitan,
    Cat,
    SkyWarden,
    Lich,
    ArenaChampion,
    Parrot,
    CaveBrute,
}

impl MobKind {
    pub fn index(self) -> u8 {
        match self {
            MobKind::Pig => 0,
            MobKind::Sheep => 1,
            MobKind::Cow => 2,
            MobKind::Zombie => 3,
            MobKind::Skeleton => 4,
            MobKind::Spider => 5,
            MobKind::Creeper => 6,
            MobKind::Bat => 7,
            MobKind::Piglin => 8,
            MobKind::WitherSkeleton => 9,
            MobKind::Wolf => 10,
            MobKind::IronGolem => 11,
            MobKind::Horse => 12,
            MobKind::Enderman => 13,
            MobKind::EnderDragon => 14,
            MobKind::Raider => 15,
            MobKind::AncientGolem => 16,
            MobKind::Scorpion => 17,
            MobKind::CrystalCrawler => 18,
            MobKind::IceWraith => 19,
            MobKind::CrystalWarden => 20,
            MobKind::FrostTitan => 21,
            MobKind::Cat => 22,
            MobKind::SkyWarden => 23,
            MobKind::Lich => 24,
            MobKind::ArenaChampion => 25,
            MobKind::Parrot => 26,
            MobKind::CaveBrute => 27,
        }
    }
    pub fn from_index(i: u8) -> Option<MobKind> {
        match i {
            0 => Some(MobKind::Pig),
            1 => Some(MobKind::Sheep),
            2 => Some(MobKind::Cow),
            3 => Some(MobKind::Zombie),
            4 => Some(MobKind::Skeleton),
            5 => Some(MobKind::Spider),
            6 => Some(MobKind::Creeper),
            7 => Some(MobKind::Bat),
            8 => Some(MobKind::Piglin),
            9 => Some(MobKind::WitherSkeleton),
            10 => Some(MobKind::Wolf),
            11 => Some(MobKind::IronGolem),
            12 => Some(MobKind::Horse),
            13 => Some(MobKind::Enderman),
            14 => Some(MobKind::EnderDragon),
            15 => Some(MobKind::Raider),
            16 => Some(MobKind::AncientGolem),
            17 => Some(MobKind::Scorpion),
            18 => Some(MobKind::CrystalCrawler),
            19 => Some(MobKind::IceWraith),
            20 => Some(MobKind::CrystalWarden),
            21 => Some(MobKind::FrostTitan),
            22 => Some(MobKind::Cat),
            23 => Some(MobKind::SkyWarden),
            24 => Some(MobKind::Lich),
            25 => Some(MobKind::ArenaChampion),
            26 => Some(MobKind::Parrot),
            27 => Some(MobKind::CaveBrute),
            _ => None,
        }
    }
    pub fn hostile(self) -> bool {
        matches!(
            self,
            MobKind::Zombie
                | MobKind::Skeleton
                | MobKind::Spider
                | MobKind::Creeper
                | MobKind::Piglin
                | MobKind::WitherSkeleton
                | MobKind::EnderDragon
                | MobKind::Raider
                | MobKind::AncientGolem
                | MobKind::Scorpion
                | MobKind::CrystalCrawler
                | MobKind::IceWraith
                | MobKind::CrystalWarden
                | MobKind::FrostTitan
                | MobKind::SkyWarden
                | MobKind::Lich
                | MobKind::ArenaChampion
                | MobKind::CaveBrute
        )
    }
    pub fn max_health(self) -> f32 {
        match self {
            MobKind::Pig => 10.0,
            MobKind::Sheep => 8.0,
            MobKind::Cow => 10.0,
            MobKind::Zombie => 20.0,
            MobKind::Skeleton => 10.0,
            MobKind::Spider => 8.0,
            MobKind::Creeper => 10.0,
            MobKind::Bat => 6.0,
            MobKind::Piglin => 12.0,
            MobKind::WitherSkeleton => 16.0,
            MobKind::Wolf => 8.0,
            MobKind::IronGolem => 60.0,
            MobKind::Horse => 20.0,
            MobKind::Enderman => 20.0,
            MobKind::EnderDragon => 200.0,
            MobKind::Raider => 18.0,
            MobKind::AncientGolem => 300.0,
            MobKind::Scorpion => 12.0,
            MobKind::CrystalCrawler => 18.0,
            MobKind::IceWraith => 16.0,
            MobKind::CrystalWarden => 260.0,
            MobKind::FrostTitan => 340.0,
            MobKind::Cat => 8.0,
            MobKind::SkyWarden => 300.0,
            MobKind::Lich => 260.0,
            MobKind::ArenaChampion => 240.0,
            MobKind::Parrot => 6.0,
            MobKind::CaveBrute => 60.0,
        }
    }
    pub fn half_width(self) -> f32 {
        match self {
            MobKind::Pig => 0.42,
            MobKind::Sheep => 0.45,
            MobKind::Cow => 0.5,
            MobKind::Zombie => 0.32,
            MobKind::Skeleton => 0.32,
            MobKind::Spider => 0.7,
            MobKind::Creeper => 0.34,
            MobKind::Bat => 0.22,
            MobKind::Piglin => 0.32,
            MobKind::WitherSkeleton => 0.32,
            MobKind::Wolf => 0.4,
            MobKind::IronGolem => 0.45,
            MobKind::Horse => 0.55,
            MobKind::Enderman => 0.35,
            MobKind::EnderDragon => 2.2,
            MobKind::Raider => 0.33,
            MobKind::AncientGolem => 0.75,
            MobKind::Scorpion => 0.55,
            MobKind::CrystalCrawler => 0.5,
            MobKind::IceWraith => 0.38,
            MobKind::CrystalWarden => 0.8,
            MobKind::FrostTitan => 0.95,
            MobKind::Cat => 0.3,
            MobKind::SkyWarden => 0.8,
            MobKind::Lich => 0.42,
            MobKind::ArenaChampion => 0.45,
            MobKind::Parrot => 0.22,
            MobKind::CaveBrute => 0.5,
        }
    }
    pub fn height(self) -> f32 {
        match self {
            MobKind::Pig => 0.95,
            MobKind::Sheep => 1.2,
            MobKind::Cow => 1.35,
            MobKind::Zombie => 1.85,
            MobKind::Skeleton => 1.85,
            MobKind::Spider => 0.6,
            MobKind::Creeper => 1.7,
            MobKind::Bat => 0.45,
            MobKind::Piglin => 1.8,
            MobKind::WitherSkeleton => 1.85,
            MobKind::Wolf => 0.85,
            MobKind::IronGolem => 2.62,
            MobKind::Horse => 1.75,
            MobKind::Enderman => 2.4,
            MobKind::EnderDragon => 2.6,
            MobKind::Raider => 1.85,
            MobKind::AncientGolem => 3.1,
            MobKind::Scorpion => 0.55,
            MobKind::CrystalCrawler => 0.6,
            MobKind::IceWraith => 2.0,
            MobKind::CrystalWarden => 3.5,
            MobKind::FrostTitan => 4.0,
            MobKind::Cat => 0.55,
            MobKind::SkyWarden => 3.3,
            MobKind::Lich => 2.4,
            MobKind::ArenaChampion => 2.2,
            MobKind::Parrot => 0.62,
            MobKind::CaveBrute => 2.25,
        }
    }
    pub fn speed(self) -> f32 {
        match self {
            MobKind::Pig => 1.3,
            MobKind::Sheep => 1.2,
            MobKind::Cow => 1.1,
            MobKind::Zombie => 2.5,
            MobKind::Skeleton => 2.2,
            MobKind::Spider => 3.2,
            MobKind::Creeper => 2.1,
            MobKind::Bat => 3.4,
            MobKind::Piglin => 2.3,
            MobKind::WitherSkeleton => 2.2,
            MobKind::Wolf => 2.8,
            MobKind::IronGolem => 1.4,
            MobKind::Horse => 1.9,
            MobKind::Enderman => 2.6,
            MobKind::EnderDragon => 8.0,
            MobKind::Raider => 2.8,
            MobKind::AncientGolem => 1.7,
            MobKind::Scorpion => 3.4,
            MobKind::CrystalCrawler => 2.7,
            MobKind::IceWraith => 2.2,
            MobKind::CrystalWarden => 1.5,
            MobKind::FrostTitan => 1.4,
            MobKind::Cat => 2.8,
            MobKind::SkyWarden => 1.6,
            MobKind::Lich => 2.3,
            MobKind::ArenaChampion => 3.3,
            MobKind::Parrot => 2.8,
            MobKind::CaveBrute => 2.1,
        }
    }
    pub fn body_color_tile(self) -> u8 {
        match self {
            MobKind::Pig => t::PIG_SKIN,
            MobKind::Sheep => t::SHEEP_WOOL,
            MobKind::Cow => t::COW_SKIN,
            MobKind::Zombie => t::ZOMBIE_SKIN,
            MobKind::Skeleton => t::SKELETON_SKIN,
            MobKind::Spider => t::SPIDER_SKIN,
            MobKind::Creeper => t::CREEPER_SKIN,
            MobKind::Bat => t::BAT_SKIN,
            MobKind::Piglin => t::PIGLIN_SKIN,
            MobKind::WitherSkeleton => t::WITHER_SKIN,
            MobKind::Wolf => t::WOLF_SKIN,
            MobKind::IronGolem => t::GOLEM_SKIN,
            MobKind::Horse => t::HORSE_SKIN,
            MobKind::Enderman => t::WOOL_WHITE + 7,
            MobKind::EnderDragon => t::OBSIDIAN,
            MobKind::Raider => t::WITHER_SKIN,
            MobKind::AncientGolem => t::GOLEM_SKIN,
            MobKind::Scorpion => t::WITHER_SKIN,
            MobKind::CrystalCrawler => t::AMETHYST_BLOCK,
            MobKind::IceWraith => t::ICE,
            MobKind::CrystalWarden => t::AMETHYST_BLOCK,
            MobKind::FrostTitan => t::ICE,
            MobKind::Cat => t::WOOL_WHITE + 2,
            MobKind::SkyWarden => t::SEA_LANTERN,
            MobKind::Lich => t::WOOL_WHITE + 7,
            MobKind::ArenaChampion => t::GOLD_BLOCK,
            MobKind::Parrot => t::WOOL_WHITE + 1,
            MobKind::CaveBrute => t::GOLEM_SKIN,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            MobKind::Pig => "Pig",
            MobKind::Sheep => "Sheep",
            MobKind::Cow => "Cow",
            MobKind::Zombie => "Zombie",
            MobKind::Skeleton => "Skeleton",
            MobKind::Spider => "Spider",
            MobKind::Creeper => "Creeper",
            MobKind::Bat => "Bat",
            MobKind::Piglin => "Zombie Piglin",
            MobKind::WitherSkeleton => "Wither Skeleton",
            MobKind::Wolf => "Wolf",
            MobKind::IronGolem => "Iron Golem",
            MobKind::Horse => "Horse",
            MobKind::Enderman => "Enderman",
            MobKind::EnderDragon => "Ender Dragon",
            MobKind::Raider => "Raider",
            MobKind::AncientGolem => "Ancient Golem",
            MobKind::Scorpion => "Scorpion",
            MobKind::CrystalCrawler => "Crystal Crawler",
            MobKind::IceWraith => "Ice Wraith",
            MobKind::CrystalWarden => "Crystal Warden",
            MobKind::FrostTitan => "Frost Titan",
            MobKind::Cat => "Cat",
            MobKind::SkyWarden => "Sky Warden",
            MobKind::Lich => "Ancient Lich",
            MobKind::ArenaChampion => "Arena Champion",
            MobKind::Parrot => "Parrot",
            MobKind::CaveBrute => "Cave Brute",
        }
    }
}

#[derive(Clone, Copy)]
struct BoxDef {
    cx: f32,
    cy: f32,
    cz: f32,
    sx: f32,
    sy: f32,
    sz: f32,
    tile: u8,
    front: Option<u8>,
    /// swing group: 0 = static, 1/2 = alternating leg pairs
    swing: u8,
    pivot_y: f32,
}

fn boxes_for(kind: MobKind) -> Vec<BoxDef> {
    let bx = |cx, cy, cz, sx, sy, sz, tile, front, swing, pivot_y| BoxDef { cx, cy, cz, sx, sy, sz, tile, front, swing, pivot_y };
    match kind {
        MobKind::Pig => {
            let mut v = vec![
                bx(0.0, 0.56, 0.0, 0.62, 0.5, 0.95, t::PIG_SKIN, None, 0, 0.0),
                bx(0.0, 0.68, 0.64, 0.5, 0.48, 0.45, t::PIG_SKIN, Some(t::PIG_FACE), 0, 0.0),
            ];
            for (sx, sz, sw) in [(-0.2, 0.3, 1), (0.2, 0.3, 2), (-0.2, -0.3, 2), (0.2, -0.3, 1)] {
                v.push(bx(sx, 0.2, sz, 0.18, 0.4, 0.18, t::PIG_SKIN, None, sw, 0.4));
            }
            v
        }
        MobKind::Sheep => {
            let mut v = vec![
                bx(0.0, 0.76, 0.0, 0.72, 0.62, 1.0, t::SHEEP_WOOL, None, 0, 0.0),
                bx(0.0, 0.94, 0.64, 0.44, 0.44, 0.44, t::SHEEP_WOOL, Some(t::SHEEP_FACE), 0, 0.0),
            ];
            for (sx, sz, sw) in [(-0.23, 0.32, 1), (0.23, 0.32, 2), (-0.23, -0.32, 2), (0.23, -0.32, 1)] {
                v.push(bx(sx, 0.22, sz, 0.17, 0.44, 0.17, t::LEG_DARK, None, sw, 0.44));
            }
            v
        }
        MobKind::Cow => {
            let mut v = vec![
                bx(0.0, 0.86, 0.0, 0.78, 0.68, 1.15, t::COW_SKIN, None, 0, 0.0),
                bx(0.0, 1.02, 0.76, 0.48, 0.48, 0.45, t::COW_SKIN, Some(t::COW_FACE), 0, 0.0),
            ];
            for (sx, sz, sw) in [(-0.25, 0.38, 1), (0.25, 0.38, 2), (-0.25, -0.38, 2), (0.25, -0.38, 1)] {
                v.push(bx(sx, 0.25, sz, 0.2, 0.5, 0.2, t::COW_SKIN, None, sw, 0.5));
            }
            v
        }
        MobKind::Zombie => {
            let bx_ = |cx, cy, cz, sx, sy, sz, tile, front, swing, pivot_y| bx(cx, cy, cz, sx, sy, sz, tile, front, swing, pivot_y);
            vec![
                bx_(-0.13, 0.36, 0.0, 0.22, 0.72, 0.24, t::ZOMBIE_SKIN, None, 1, 0.72),
                bx_(0.13, 0.36, 0.0, 0.22, 0.72, 0.24, t::ZOMBIE_SKIN, None, 2, 0.72),
                bx_(0.0, 1.03, 0.0, 0.5, 0.66, 0.28, t::ZOMBIE_SKIN, None, 0, 0.0),
                bx_(0.34, 1.24, 0.3, 0.18, 0.18, 0.66, t::ZOMBIE_SKIN, None, 0, 0.0),
                bx_(-0.34, 1.24, 0.3, 0.18, 0.18, 0.66, t::ZOMBIE_SKIN, None, 0, 0.0),
                bx_(0.0, 1.58, 0.0, 0.48, 0.48, 0.48, t::ZOMBIE_SKIN, Some(t::ZOMBIE_FACE), 0, 0.0),
            ]
        }
        MobKind::Skeleton => vec![
            // thin bone legs, narrow ribcage, skinny arms held forward, skull
            bx(-0.11, 0.38, 0.0, 0.13, 0.76, 0.15, t::SKELETON_SKIN, None, 1, 0.76),
            bx(0.11, 0.38, 0.0, 0.13, 0.76, 0.15, t::SKELETON_SKIN, None, 2, 0.76),
            bx(0.0, 1.06, 0.0, 0.36, 0.62, 0.2, t::SKELETON_SKIN, None, 0, 0.0),
            bx(0.28, 1.2, 0.28, 0.12, 0.12, 0.68, t::SKELETON_SKIN, None, 0, 0.0),
            bx(-0.28, 1.2, 0.28, 0.12, 0.12, 0.68, t::SKELETON_SKIN, None, 0, 0.0),
            bx(0.0, 1.58, 0.0, 0.46, 0.46, 0.46, t::SKELETON_SKIN, Some(t::SKELETON_FACE), 0, 0.0),
        ],
        MobKind::Spider => {
            let mut v = vec![
                bx(0.0, 0.34, -0.3, 0.62, 0.42, 0.74, t::SPIDER_SKIN, None, 0, 0.0),
                bx(0.0, 0.32, 0.36, 0.46, 0.38, 0.42, t::SPIDER_SKIN, Some(t::SPIDER_FACE), 0, 0.0),
            ];
            // eight long legs, four per side, alternating swing groups
            for (i, lz) in [-0.5f32, -0.18, 0.14, 0.44].iter().enumerate() {
                let sw1 = if i % 2 == 0 { 1 } else { 2 };
                let sw2 = if i % 2 == 0 { 2 } else { 1 };
                v.push(bx(0.55, 0.34, *lz, 0.62, 0.11, 0.11, t::SPIDER_SKIN, None, sw1, 0.34));
                v.push(bx(-0.55, 0.34, *lz, 0.62, 0.11, 0.11, t::SPIDER_SKIN, None, sw2, 0.34));
            }
            v
        }
        MobKind::Creeper => vec![
            bx(-0.17, 0.2, 0.16, 0.2, 0.4, 0.2, t::CREEPER_SKIN, None, 1, 0.4),
            bx(0.17, 0.2, 0.16, 0.2, 0.4, 0.2, t::CREEPER_SKIN, None, 2, 0.4),
            bx(-0.17, 0.2, -0.16, 0.2, 0.4, 0.2, t::CREEPER_SKIN, None, 2, 0.4),
            bx(0.17, 0.2, -0.16, 0.2, 0.4, 0.2, t::CREEPER_SKIN, None, 1, 0.4),
            bx(0.0, 0.74, 0.0, 0.48, 0.78, 0.3, t::CREEPER_SKIN, None, 0, 0.0),
            bx(0.0, 1.4, 0.0, 0.52, 0.52, 0.52, t::CREEPER_SKIN, Some(t::CREEPER_FACE), 0, 0.0),
        ],
        MobKind::Bat => vec![
            bx(0.0, 0.16, 0.0, 0.22, 0.2, 0.26, t::BAT_SKIN, None, 0, 0.0),
            // two flat wings that flap around the body axis
            bx(-0.32, 0.18, 0.0, 0.46, 0.05, 0.32, t::BAT_SKIN, None, 1, 0.0),
            bx(0.32, 0.18, 0.0, 0.46, 0.05, 0.32, t::BAT_SKIN, None, 2, 0.0),
        ],
        MobKind::Piglin => vec![
            // hunched zombie piglin with a gold sword
            bx(-0.13, 0.36, 0.0, 0.22, 0.72, 0.24, t::PIGLIN_SKIN, None, 1, 0.72),
            bx(0.13, 0.36, 0.0, 0.22, 0.72, 0.24, t::PIGLIN_SKIN, None, 2, 0.72),
            bx(0.0, 1.03, 0.0, 0.5, 0.66, 0.28, t::PIGLIN_SKIN, None, 0, 0.0),
            bx(0.34, 1.24, 0.3, 0.18, 0.18, 0.66, t::PIGLIN_SKIN, None, 0, 0.0),
            bx(-0.34, 1.24, 0.3, 0.18, 0.18, 0.66, t::PIGLIN_SKIN, None, 0, 0.0),
            bx(0.0, 1.58, 0.0, 0.48, 0.48, 0.48, t::PIGLIN_SKIN, Some(t::PIGLIN_FACE), 0, 0.0),
            bx(0.42, 1.3, 0.52, 0.1, 0.14, 0.62, t::GOLD_BLOCK, None, 0, 0.0),
        ],
        MobKind::WitherSkeleton => vec![
            // tall, black, charcoal-boned skeleton
            bx(-0.11, 0.38, 0.0, 0.13, 0.76, 0.15, t::WITHER_SKIN, None, 1, 0.76),
            bx(0.11, 0.38, 0.0, 0.13, 0.76, 0.15, t::WITHER_SKIN, None, 2, 0.76),
            bx(0.0, 1.06, 0.0, 0.36, 0.62, 0.2, t::WITHER_SKIN, None, 0, 0.0),
            bx(0.28, 1.2, 0.28, 0.12, 0.12, 0.68, t::WITHER_SKIN, None, 0, 0.0),
            bx(-0.28, 1.2, 0.28, 0.12, 0.12, 0.68, t::WITHER_SKIN, None, 0, 0.0),
            bx(0.0, 1.58, 0.0, 0.46, 0.46, 0.46, t::WITHER_SKIN, Some(t::WITHER_FACE), 0, 0.0),
            bx(0.36, 1.45, 0.66, 0.08, 0.14, 0.8, t::WITHER_SKIN, None, 0, 0.0),
        ],
        MobKind::Wolf => {
            let mut v = vec![
                bx(0.0, 0.56, 0.0, 0.44, 0.42, 0.86, t::WOLF_SKIN, None, 0, 0.0),
                bx(0.0, 0.68, 0.52, 0.38, 0.36, 0.4, t::WOLF_SKIN, Some(t::WOLF_FACE), 0, 0.0),
                bx(0.0, 0.68, -0.5, 0.12, 0.12, 0.36, t::WOLF_SKIN, None, 0, 0.0),
            ];
            for (sx, sz, sw) in [(-0.14f32, 0.28f32, 1), (0.14, 0.28, 2), (-0.14, -0.28, 2), (0.14, -0.28, 1)] {
                v.push(bx(sx, 0.18, sz, 0.16, 0.36, 0.16, t::WOLF_SKIN, None, sw, 0.36));
            }
            v
        }
        MobKind::IronGolem => vec![
            bx(-0.22, 0.55, 0.0, 0.3, 1.1, 0.32, t::GOLEM_SKIN, None, 1, 1.1),
            bx(0.22, 0.55, 0.0, 0.3, 1.1, 0.32, t::GOLEM_SKIN, None, 2, 1.1),
            bx(0.0, 1.65, 0.0, 0.9, 1.0, 0.5, t::GOLEM_SKIN, None, 0, 0.0),
            bx(-0.64, 1.55, 0.16, 0.3, 1.3, 0.3, t::GOLEM_SKIN, None, 0, 0.0),
            bx(0.64, 1.55, 0.16, 0.3, 1.3, 0.3, t::GOLEM_SKIN, None, 0, 0.0),
            bx(0.0, 2.34, 0.04, 0.55, 0.55, 0.5, t::GOLEM_SKIN, Some(t::GOLEM_FACE), 0, 0.0),
        ],
        MobKind::Horse => {
            let mut v = vec![
                bx(0.0, 1.02, 0.0, 0.62, 0.68, 1.2, t::HORSE_SKIN, None, 0, 0.0),
                bx(0.0, 1.55, 0.62, 0.36, 0.62, 0.4, t::HORSE_SKIN, None, 0, 0.0),
                bx(0.0, 1.95, 0.82, 0.38, 0.4, 0.52, t::HORSE_SKIN, Some(t::HORSE_FACE), 0, 0.0),
            ];
            for (sx, sz, sw) in [(-0.2f32, 0.42f32, 1), (0.2, 0.42, 2), (-0.2, -0.42, 2), (0.2, -0.42, 1)] {
                v.push(bx(sx, 0.33, sz, 0.18, 0.66, 0.18, t::HORSE_SKIN, None, sw, 0.66));
            }
            v
        }
        MobKind::Scorpion => {
            let mut v = vec![
                bx(0.0, 0.28, 0.0, 0.62, 0.28, 1.05, t::WITHER_SKIN, None, 0, 0.0),
                bx(0.0, 0.32, 0.62, 0.42, 0.26, 0.4, t::WITHER_SKIN, Some(t::PIGLIN_FACE), 0, 0.0),
                bx(0.0, 0.45, -0.68, 0.22, 0.22, 0.42, t::WITHER_SKIN, None, 0, 0.0),
                bx(0.0, 0.72, -0.86, 0.18, 0.28, 0.2, t::WITHER_SKIN, None, 0, 0.0),
                bx(0.0, 1.0, -0.72, 0.14, 0.3, 0.14, t::REDSTONE_DUST, None, 0, 0.0),
                bx(-0.42, 0.3, 0.82, 0.2, 0.16, 0.45, t::WITHER_SKIN, None, 1, 0.3),
                bx(0.42, 0.3, 0.82, 0.2, 0.16, 0.45, t::WITHER_SKIN, None, 2, 0.3),
            ];
            for (sx, sz, sw) in [(-0.42f32, 0.3f32, 1), (0.42, 0.3, 2), (-0.42, -0.1, 2), (0.42, -0.1, 1), (-0.4, -0.45, 1), (0.4, -0.45, 2)] {
                v.push(bx(sx, 0.15, sz, 0.34, 0.08, 0.08, t::WITHER_SKIN, None, sw, 0.2));
            }
            v
        }
        MobKind::CrystalCrawler => {
            let mut v = vec![
                bx(0.0, 0.36, 0.0, 0.7, 0.34, 0.95, t::AMETHYST_BLOCK, None, 0, 0.0),
                bx(0.0, 0.42, 0.56, 0.42, 0.32, 0.38, t::GEODE_SHELL, Some(t::SEA_LANTERN), 0, 0.0),
                bx(0.0, 0.66, -0.1, 0.32, 0.3, 0.5, t::GEODE_SHELL, None, 0, 0.0),
            ];
            for (sx, sz, sw) in [(-0.42f32, 0.3f32, 1), (0.42, 0.3, 2), (-0.42, -0.25, 2), (0.42, -0.25, 1)] {
                v.push(bx(sx, 0.18, sz, 0.14, 0.36, 0.14, t::GEODE_SHELL, None, sw, 0.36));
            }
            v
        }
        MobKind::IceWraith => vec![
            bx(0.0, 1.05, 0.0, 0.56, 1.1, 0.44, t::WOOL_WHITE, None, 0, 0.0),
            bx(0.0, 1.85, 0.02, 0.5, 0.5, 0.5, t::ICE, Some(t::SKELETON_FACE), 0, 0.0),
            bx(-0.36, 1.45, 0.12, 0.16, 0.8, 0.2, t::WOOL_WHITE, None, 1, 1.0),
            bx(0.36, 1.45, 0.12, 0.16, 0.8, 0.2, t::WOOL_WHITE, None, 2, 1.0),
            bx(0.0, 0.42, 0.0, 0.44, 0.35, 0.36, t::ICE, None, 0, 0.0),
        ],
        MobKind::CrystalWarden => vec![
            bx(-0.36, 0.72, 0.0, 0.42, 1.44, 0.44, t::GEODE_SHELL, None, 1, 1.44),
            bx(0.36, 0.72, 0.0, 0.42, 1.44, 0.44, t::GEODE_SHELL, None, 2, 1.44),
            bx(0.0, 2.0, 0.0, 1.15, 1.15, 0.68, t::AMETHYST_BLOCK, None, 0, 0.0),
            bx(0.0, 2.05, 0.38, 0.34, 0.34, 0.12, t::SEA_LANTERN, None, 0, 0.0),
            bx(-0.86, 1.9, 0.15, 0.38, 1.4, 0.4, t::AMETHYST_BLOCK, None, 0, 0.0),
            bx(0.86, 1.9, 0.15, 0.38, 1.4, 0.4, t::AMETHYST_BLOCK, None, 0, 0.0),
            bx(-0.86, 2.66, 0.15, 0.5, 0.3, 0.5, t::GEODE_SHELL, None, 0, 0.0),
            bx(0.86, 2.66, 0.15, 0.5, 0.3, 0.5, t::GEODE_SHELL, None, 0, 0.0),
            bx(0.0, 2.86, 0.05, 0.64, 0.64, 0.6, t::AMETHYST_BLOCK, Some(t::SEA_LANTERN), 0, 0.0),
            bx(0.0, 3.3, 0.05, 0.28, 0.42, 0.28, t::GEODE_SHELL, None, 0, 0.0),
        ],
        MobKind::FrostTitan => vec![
            bx(-0.42, 0.8, 0.0, 0.5, 1.6, 0.52, t::ICE, None, 1, 1.6),
            bx(0.42, 0.8, 0.0, 0.5, 1.6, 0.52, t::ICE, None, 2, 1.6),
            bx(0.0, 2.25, 0.0, 1.35, 1.35, 0.82, t::SNOW, None, 0, 0.0),
            bx(0.0, 2.3, 0.44, 0.42, 0.42, 0.12, t::SEA_LANTERN, None, 0, 0.0),
            bx(-1.0, 2.15, 0.2, 0.46, 1.7, 0.5, t::ICE, None, 0, 0.0),
            bx(1.0, 2.15, 0.2, 0.46, 1.7, 0.5, t::ICE, None, 0, 0.0),
            bx(-1.0, 3.05, 0.2, 0.56, 0.32, 0.58, t::SNOW, None, 0, 0.0),
            bx(1.0, 3.05, 0.2, 0.56, 0.32, 0.58, t::SNOW, None, 0, 0.0),
            bx(0.0, 3.35, 0.05, 0.76, 0.76, 0.72, t::ICE, Some(t::GOLEM_FACE), 0, 0.0),
            bx(-0.25, 3.85, 0.05, 0.18, 0.4, 0.18, t::ICE, None, 0, 0.0),
            bx(0.0, 3.95, 0.05, 0.18, 0.5, 0.18, t::SNOW, None, 0, 0.0),
            bx(0.25, 3.85, 0.05, 0.18, 0.4, 0.18, t::ICE, None, 0, 0.0),
        ],
        MobKind::SkyWarden => vec![
            bx(-0.36, 0.65, 0.0, 0.4, 1.3, 0.42, t::SNOW, None, 1, 1.3),
            bx(0.36, 0.65, 0.0, 0.4, 1.3, 0.42, t::SNOW, None, 2, 1.3),
            bx(0.0, 1.9, 0.0, 1.15, 1.2, 0.66, t::SEA_LANTERN, None, 0, 0.0),
            bx(0.0, 1.95, 0.37, 0.3, 0.3, 0.1, t::GOLD_BLOCK, None, 0, 0.0),
            bx(-0.85, 1.85, 0.15, 0.36, 1.45, 0.38, t::SNOW, None, 0, 0.0),
            bx(0.85, 1.85, 0.15, 0.36, 1.45, 0.38, t::SNOW, None, 0, 0.0),
            bx(0.0, 2.74, 0.05, 0.68, 0.68, 0.62, t::SEA_LANTERN, Some(t::GOLEM_FACE), 0, 0.0),
            bx(-0.24, 3.22, 0.05, 0.16, 0.36, 0.16, t::GOLD_BLOCK, None, 0, 0.0),
            bx(0.0, 3.32, 0.05, 0.16, 0.48, 0.16, t::GOLD_BLOCK, None, 0, 0.0),
            bx(0.24, 3.22, 0.05, 0.16, 0.36, 0.16, t::GOLD_BLOCK, None, 0, 0.0),
        ],
        MobKind::Lich => vec![
            bx(0.0, 0.82, 0.0, 0.62, 1.28, 0.44, t::WOOL_WHITE + 7, None, 1, 0.0),
            bx(0.0, 1.75, 0.02, 0.56, 0.56, 0.52, t::WOOL_WHITE + 7, Some(t::SKELETON_FACE), 0, 0.0),
            bx(0.0, 2.08, 0.02, 0.5, 0.16, 0.46, t::GOLD_BLOCK, None, 0, 0.0),
            bx(-0.16, 2.22, 0.02, 0.12, 0.2, 0.12, t::GOLD_BLOCK, None, 0, 0.0),
            bx(0.0, 2.26, 0.02, 0.12, 0.26, 0.12, t::GOLD_BLOCK, None, 0, 0.0),
            bx(0.16, 2.22, 0.02, 0.12, 0.2, 0.12, t::GOLD_BLOCK, None, 0, 0.0),
            bx(0.0, 1.35, 0.0, 0.72, 0.16, 0.5, t::WOOL_WHITE + 6, None, 0, 0.0),
            bx(-0.42, 1.22, 0.16, 0.16, 0.9, 0.2, t::WOOL_WHITE + 7, None, 0, 0.0),
            bx(0.42, 1.22, 0.16, 0.16, 0.9, 0.2, t::WOOL_WHITE + 7, None, 0, 0.0),
            bx(0.5, 1.1, 0.42, 0.08, 0.08, 1.35, t::STICK, None, 0, 0.0),
            bx(0.5, 1.1, 0.84, 0.2, 0.2, 0.2, t::AMETHYST_BLOCK, None, 0, 0.0),
        ],
        MobKind::ArenaChampion => vec![
            bx(-0.16, 0.42, 0.0, 0.24, 0.84, 0.26, t::IRON_INGOT, None, 1, 0.84),
            bx(0.16, 0.42, 0.0, 0.24, 0.84, 0.26, t::IRON_INGOT, None, 2, 0.84),
            bx(0.0, 1.2, 0.0, 0.58, 0.76, 0.34, t::GOLD_BLOCK, None, 0, 0.0),
            bx(0.0, 1.05, -0.2, 0.56, 0.9, 0.08, t::WOOL_WHITE + 1, None, 0, 0.0),
            bx(-0.4, 1.3, 0.1, 0.18, 0.62, 0.22, t::GOLD_BLOCK, None, 0, 0.0),
            bx(0.4, 1.3, 0.1, 0.18, 0.62, 0.22, t::GOLD_BLOCK, None, 0, 0.0),
            bx(0.0, 1.82, 0.02, 0.5, 0.5, 0.5, t::IRON_INGOT, Some(t::GOLEM_FACE), 0, 0.0),
            bx(0.0, 2.16, 0.02, 0.14, 0.3, 0.3, t::WOOL_WHITE + 1, None, 0, 0.0),
            bx(0.42, 1.25, 0.5, 0.1, 0.18, 1.0, t::IRON_INGOT, None, 0, 0.0),
        ],
        MobKind::CaveBrute => vec![
            bx(-0.28, 0.55, 0.0, 0.36, 1.1, 0.4, t::GOLEM_SKIN, None, 1, 1.1),
            bx(0.28, 0.55, 0.0, 0.36, 1.1, 0.4, t::GOLEM_SKIN, None, 2, 1.1),
            bx(0.0, 1.55, 0.0, 0.95, 0.95, 0.6, t::GOLEM_SKIN, None, 0, 0.0),
            bx(0.0, 1.6, 0.32, 0.28, 0.28, 0.1, t::AMETHYST_BLOCK, None, 0, 0.0),
            bx(-0.68, 1.5, 0.12, 0.3, 1.15, 0.34, t::GOLEM_SKIN, None, 0, 0.0),
            bx(0.68, 1.5, 0.12, 0.3, 1.15, 0.34, t::GOLEM_SKIN, None, 0, 0.0),
            bx(0.0, 2.12, 0.04, 0.55, 0.55, 0.5, t::GOLEM_SKIN, Some(t::GOLEM_FACE), 0, 0.0),
            bx(0.0, 2.5, 0.04, 0.2, 0.3, 0.2, t::AMETHYST_BLOCK, None, 0, 0.0),
        ],
        MobKind::Parrot => vec![
            bx(0.0, 0.34, 0.0, 0.3, 0.32, 0.44, t::WOOL_WHITE + 1, None, 0, 0.0),
            bx(0.0, 0.42, 0.06, 0.24, 0.28, 0.3, t::WOOL_WHITE + 3, None, 0, 0.0),
            bx(0.0, 0.58, 0.26, 0.26, 0.26, 0.26, t::WOOL_WHITE + 4, Some(t::GOLD_INGOT), 0, 0.0),
            bx(0.0, 0.56, 0.42, 0.1, 0.12, 0.14, t::BONE, None, 0, 0.0),
            bx(-0.2, 0.36, 0.02, 0.08, 0.26, 0.34, t::WOOL_WHITE + 5, None, 1, 0.2),
            bx(0.2, 0.36, 0.02, 0.08, 0.26, 0.34, t::WOOL_WHITE + 5, None, 2, 0.2),
            bx(0.0, 0.26, -0.3, 0.1, 0.1, 0.34, t::WOOL_WHITE + 5, None, 0, 0.0),
            bx(-0.08, 0.17, 0.0, 0.07, 0.16, 0.07, t::GOLD_BLOCK, None, 0, 0.0),
            bx(0.08, 0.17, 0.0, 0.07, 0.16, 0.07, t::GOLD_BLOCK, None, 0, 0.0),
        ],
        MobKind::Cat => {
            let mut v = vec![
                bx(0.0, 0.36, 0.0, 0.36, 0.3, 0.62, t::WOOL_WHITE + 2, None, 0, 0.0),
                bx(0.0, 0.55, 0.42, 0.36, 0.34, 0.34, t::WOOL_WHITE + 2, Some(t::SHEEP_FACE), 0, 0.0),
                bx(-0.11, 0.76, 0.42, 0.08, 0.1, 0.06, t::WOOL_WHITE + 2, None, 0, 0.0),
                bx(0.11, 0.76, 0.42, 0.08, 0.1, 0.06, t::WOOL_WHITE + 2, None, 0, 0.0),
                bx(0.0, 0.5, -0.48, 0.1, 0.1, 0.45, t::WOOL_WHITE + 2, None, 0, 0.0),
            ];
            for (sx, sz, sw) in [(-0.13f32, 0.2f32, 1), (0.13, 0.2, 2), (-0.13, -0.2, 2), (0.13, -0.2, 1)] {
                v.push(bx(sx, 0.12, sz, 0.12, 0.24, 0.12, t::WOOL_WHITE + 2, None, sw, 0.24));
            }
            v
        }
        MobKind::Enderman => {
            let mut v = vec![
                bx(0.0, 1.25, 0.0, 0.34, 1.0, 0.26, t::WOOL_WHITE + 7, None, 0, 0.0),
                bx(0.0, 2.15, 0.0, 0.5, 0.5, 0.5, t::WOOL_WHITE + 7, Some(t::WITHER_FACE), 0, 0.0),
                bx(-0.43, 1.35, 0.15, 0.16, 1.45, 0.16, t::WOOL_WHITE + 7, None, 0, 0.0),
                bx(0.43, 1.35, 0.15, 0.16, 1.45, 0.16, t::WOOL_WHITE + 7, None, 0, 0.0),
            ];
            for (sx, sz, sw) in [(-0.15f32, 0.06f32, 1), (0.15, 0.06, 2), (-0.15, -0.08, 2), (0.15, -0.08, 1)] {
                v.push(bx(sx, 0.55, sz, 0.16, 1.1, 0.16, t::WOOL_WHITE + 7, None, sw, 1.1));
            }
            v
        }
        MobKind::Raider => vec![
            bx(-0.13, 0.36, 0.0, 0.22, 0.72, 0.24, t::WITHER_SKIN, None, 1, 0.72),
            bx(0.13, 0.36, 0.0, 0.22, 0.72, 0.24, t::WITHER_SKIN, None, 2, 0.72),
            bx(0.0, 1.03, 0.0, 0.52, 0.68, 0.3, t::WITHER_SKIN, None, 0, 0.0),
            bx(0.34, 1.2, 0.3, 0.18, 0.18, 0.66, t::WITHER_SKIN, None, 0, 28.0 * 0.0),
            bx(-0.34, 1.2, 0.3, 0.18, 0.18, 0.66, t::WITHER_SKIN, None, 0, 0.0),
            bx(0.0, 1.58, 0.0, 0.48, 0.48, 0.48, t::WITHER_SKIN, Some(t::PIGLIN_FACE), 0, 0.0),
            bx(0.44, 1.28, 0.55, 0.1, 0.16, 0.7, t::IRON_INGOT, None, 0, 0.0),
        ],
        MobKind::AncientGolem => vec![
            bx(-0.36, 0.65, 0.0, 0.42, 1.3, 0.44, t::GOLEM_SKIN, None, 1, 1.3),
            bx(0.36, 0.65, 0.0, 0.42, 1.3, 0.44, t::GOLEM_SKIN, None, 2, 1.3),
            bx(0.0, 1.95, 0.0, 1.25, 1.3, 0.72, t::GOLEM_SKIN, None, 0, 0.0),
            bx(0.0, 1.95, 0.38, 0.35, 0.35, 0.1, t::REDSTONE_DUST, None, 0, 0.0),
            bx(-0.86, 1.85, 0.18, 0.38, 1.55, 0.4, t::GOLEM_SKIN, None, 0, 0.0),
            bx(0.86, 1.85, 0.18, 0.38, 1.55, 0.4, t::GOLEM_SKIN, None, 0, 0.0),
            bx(0.0, 2.75, 0.05, 0.72, 0.72, 0.66, t::GOLEM_SKIN, Some(t::GOLEM_FACE), 0, 0.0),
        ],
        MobKind::EnderDragon => vec![
            bx(0.0, 1.2, 0.0, 1.3, 1.0, 2.6, t::OBSIDIAN, None, 0, 0.0),
            bx(0.0, 1.85, 1.7, 0.7, 0.7, 1.4, t::OBSIDIAN, None, 0, 0.0),
            bx(0.0, 2.0, 2.55, 0.85, 0.75, 0.9, t::WOOL_WHITE + 7, Some(t::WITHER_FACE), 0, 0.0),
            bx(0.0, 1.1, -2.0, 0.5, 0.5, 2.4, t::OBSIDIAN, None, 0, 0.0),
            bx(-2.0, 1.9, 0.0, 3.2, 0.16, 1.9, t::WOOL_WHITE + 6, None, 1, 0.0),
            bx(2.0, 1.9, 0.0, 3.2, 0.16, 1.9, t::WOOL_WHITE + 6, None, 2, 0.0),
        ],
    }
}

pub struct Mob {
    pub kind: MobKind,
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32, // forward = (sin(yaw), 0, cos(yaw))
    pub health: f32,
    pub on_ground: bool,
    pub wander_timer: f32,
    pub wander_dir: Vec3,
    pub walking: bool,
    pub walk_phase: f32,
    /// free-running animation clock (idle tail/ear/head motion; not persisted)
    pub anim_time: f32,
    pub hurt_timer: f32,
    pub attack_cooldown: f32,
    pub flee_timer: f32,
    pub despawn_timer: f32,
    /// skeleton bow reload timer
    pub shoot_timer: f32,
    /// creeper fuse: counts up to 1.5 s while the player is in range, cools down otherwise
    pub fuse: f32,
    /// spider leap cooldown
    pub leap_timer: f32,
    /// bats circle around this point (their spawn spot); not persisted
    pub home: Vec3,
    /// seconds left burning after lava contact (not saved)
    pub burning: f32,
    pub burn_tick: f32,
    /// tamed pet companion (wolf with bone or cat with raw fish)
    pub tamed: bool,
    /// pet is sitting in place (toggled by right-clicking a tamed pet)
    pub sitting: bool,
    /// currently ridden by the player (AI skipped; movement driven by renderer)
    pub ridden: bool,
    /// spawned by a trial altar wave (not saved)
    pub trial: bool,
}

impl Mob {
    pub fn new(kind: MobKind, pos: Vec3) -> Self {
        Self {
            kind,
            pos,
            vel: Vec3::ZERO,
            yaw: 0.0,
            health: kind.max_health(),
            on_ground: false,
            wander_timer: 0.0,
            wander_dir: Vec3::ZERO,
            walking: false,
            walk_phase: 0.0,
            anim_time: 0.0,
            hurt_timer: 0.0,
            attack_cooldown: 0.0,
            flee_timer: 0.0,
            despawn_timer: 0.0,
            shoot_timer: 0.8,
            fuse: 0.0,
            leap_timer: 1.0,
            home: pos,
            burning: 0.0,
            burn_tick: 0.0,
            tamed: false,
            sitting: false,
            ridden: false,
            trial: false,
        }
    }

    /// Advance burning: returns true when the periodic 1 HP burn tick fires (every 0.8 s).
    pub fn tick_burn(&mut self, dt: f32) -> bool {
        if self.burning <= 0.0 {
            return false;
        }
        self.burning = (self.burning - dt).max(0.0);
        if self.burn_tick <= 0.0 {
            self.burn_tick = 0.8;
            self.hurt_timer = self.hurt_timer.max(0.2);
            return true;
        }
        self.burn_tick -= dt;
        false
    }

    pub fn forward(&self) -> Vec3 {
        Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos())
    }
}

/// Serialized mob state (written into world.mcr).
pub struct MobSave {
    pub kind: MobKind,
    pub pos: Vec3,
    pub yaw: f32,
    pub health: f32,
}

impl MobSave {
    pub fn from_mob(m: &Mob) -> Self {
        Self { kind: m.kind, pos: m.pos, yaw: m.yaw, health: m.health }
    }
    pub fn into_mob(self) -> Mob {
        let mut m = Mob::new(self.kind, self.pos);
        m.yaw = self.yaw;
        m.health = self.health.clamp(0.1, self.kind.max_health());
        m
    }
    pub fn write(&self, out: &mut Vec<u8>) {
        out.push(self.kind.index());
        for v in [self.pos.x, self.pos.y, self.pos.z, self.yaw, self.health] {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    pub fn read(r: &mut crate::world::Cursor) -> Option<Self> {
        let kind = MobKind::from_index(r.u8()?)?;
        let pos = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
        let yaw = r.f32()?;
        let health = r.f32()?;
        if !pos.is_finite() || (pos.x.abs() > 1.0e7) || (pos.z.abs() > 1.0e7) || !health.is_finite() {
            return None;
        }
        Some(Self { kind, pos, yaw, health })
    }
}

fn solid_at(world: &World, x: f32, y: f32, z: f32) -> bool {
    is_solid(world.get_block(x.floor() as i32, y.floor() as i32, z.floor() as i32))
}

fn liquid_at(world: &World, p: Vec3) -> bool {
    is_liquid(world.get_block(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32))
}

/// Axis-separated AABB resolution. Returns true if horizontal movement was blocked.
pub(crate) fn move_mob(world: &World, pos: &mut Vec3, vel: &mut Vec3, hw: f32, h: f32, dt: f32, on_ground: &mut bool, can_step: bool) {
    const EPS: f32 = 0.001;
    let overlaps = |p: Vec3| -> bool {
        let x0 = (p.x - hw + EPS).floor() as i32;
        let x1 = (p.x + hw - EPS).floor() as i32;
        let y0 = (p.y + EPS).floor() as i32;
        let y1 = (p.y + h - EPS).floor() as i32;
        let z0 = (p.z - hw + EPS).floor() as i32;
        let z1 = (p.z + hw - EPS).floor() as i32;
        for by in y0..=y1 {
            for bz in z0..=z1 {
                for bx in x0..=x1 {
                    if is_solid(world.get_block(bx, by, bz)) {
                        return true;
                    }
                }
            }
        }
        false
    };

    // X
    let dx = vel.x * dt;
    if dx != 0.0 {
        let mut p = *pos;
        p.x += dx;
        if overlaps(p) {
            if can_step && *on_ground {
                let mut up = *pos;
                up.x += dx;
                up.y += 1.01;
                if !overlaps(up) {
                    *pos = up;
                } else {
                    vel.x = 0.0;
                }
            } else {
                vel.x = 0.0;
            }
        } else {
            pos.x = p.x;
        }
    }
    // Z
    let dz = vel.z * dt;
    if dz != 0.0 {
        let mut p = *pos;
        p.z += dz;
        if overlaps(p) {
            if can_step && *on_ground {
                let mut up = *pos;
                up.z += dz;
                up.y += 1.01;
                if !overlaps(up) {
                    *pos = up;
                } else {
                    vel.z = 0.0;
                }
            } else {
                vel.z = 0.0;
            }
        } else {
            pos.z = p.z;
        }
    }
    // Y
    let dy = vel.y * dt;
    let mut grounded = false;
    if dy != 0.0 {
        let mut p = *pos;
        p.y += dy;
        if overlaps(p) {
            if dy < 0.0 {
                // snap to top of the block below
                p.y = (pos.y.floor() + 0.0001).max(pos.y + dy);
                // refine using exact block top
                let mut best = p.y;
                let y_try = (pos.y + dy).floor() as i32;
                if is_solid(world.get_block(pos.x.floor() as i32, (pos.y + dy).floor() as i32, pos.z.floor() as i32)) {
                    best = (y_try + 1) as f32 + EPS;
                }
                p.y = best;
                grounded = true;
            } else {
                p.y = pos.y;
            }
            vel.y = 0.0;
        }
        *pos = p;
    }
    if !grounded && vel.y <= 0.0 {
        let below = solid_at(world, pos.x, pos.y - 0.06, pos.z) || solid_at(world, pos.x - hw * 0.7, pos.y - 0.06, pos.z) || solid_at(world, pos.x + hw * 0.7, pos.y - 0.06, pos.z);
        grounded = below;
    }
    *on_ground = grounded;
}

/// An arrow fired by a skeleton (drawn as a bright streak via the line pipeline).
pub struct Arrow {
    pub pos: Vec3,
    pub vel: Vec3,
    pub damage: f32,
    pub life: f32,
    /// player arrows hit mobs/villagers instead of the player
    pub friendly: bool,
}

/// Advance arrows: slight gravity, block and player hits (sub-stepped so fast arrows never
/// tunnel through walls or the player).
/// Where an arrow stopped this tick: a block hit or a player hit.
#[derive(Clone, Copy, Debug)]
pub struct ArrowCue {
    pub pos: Vec3,
    pub player: bool,
}

pub fn update_arrows(world: &World, arrows: &mut Vec<Arrow>, player: &mut Player, dt: f32) -> Vec<ArrowCue> {
    let body_c = player.pos + Vec3::new(0.0, PLAYER_HEIGHT * 0.5, 0.0);
    let body_r = 0.75f32;
    let mut cues: Vec<ArrowCue> = Vec::new();
    arrows.retain_mut(|a| {
        a.life -= dt;
        if a.life <= 0.0 {
            return false;
        }
        a.vel.y -= 9.0 * dt;
        let step = a.vel * dt;
        let n = (step.length() / 0.4).ceil().max(1.0) as usize;
        let sub = step / n as f32;
        for _ in 0..n {
            a.pos += sub;
            let b = world.get_block(a.pos.x.floor() as i32, a.pos.y.floor() as i32, a.pos.z.floor() as i32);
            if b != crate::block::AIR && is_solid(b) && !is_liquid(b) {
                cues.push(ArrowCue { pos: a.pos, player: false });
                return false;
            }
            let d = a.pos - body_c;
            if !a.friendly && d.x * d.x + d.y * d.y + d.z * d.z < body_r * body_r {
                player.damage(a.damage);
                let kb = Vec3::new(a.vel.x, 0.0, a.vel.z).normalize_or_zero();
                player.vel += kb * 1.5;
                cues.push(ArrowCue { pos: a.pos, player: true });
                return false;
            }
        }
        true
    });
    if arrows.len() > 64 {
        let excess = arrows.len() - 64;
        arrows.drain(0..excess);
    }
    cues
}

/// What happened during one mob AI tick — used by the game for loot and audio cues.
#[derive(Default, Clone, Debug)]
pub struct MobTick {
    pub killed: Vec<(MobKind, Vec3)>,
    pub blasts: Vec<Vec3>,
    pub arrow_shots: Vec<Vec3>,
    pub hisses: Vec<Vec3>,
}

/// Creeper blast: destroys blocks in a ~2.6 block ball, then damages the player and nearby mobs
/// with distance falloff. Bedrock, obsidian, liquids and containers (chests, furnaces, spawners)
/// are never destroyed, so nothing stored in them can be lost.
fn explode(world: &mut World, mobs: &mut [Mob], player: &mut Player, c: Vec3) {
    let r = 2.6f32;
    let (cx, cy, cz) = (c.x.floor() as i32, c.y.floor() as i32, c.z.floor() as i32);
    for dy in -3..=3 {
        for dz in -3..=3 {
            for dx in -3..=3 {
                let (bx, by, bz) = (cx + dx, cy + dy, cz + dz);
                let bc = Vec3::new(bx as f32 + 0.5, by as f32 + 0.5, bz as f32 + 0.5);
                if bc.distance(c) > r {
                    continue;
                }
                let b = world.get_block(bx, by, bz);
                if b == crate::block::AIR || is_liquid(b) {
                    continue;
                }
                let d = def(b);
                if d.hardness < 0.0
                    || d.hardness >= 4.0
                    || matches!(b, crate::block::CHEST | crate::block::FURNACE | crate::block::SPAWNER)
                {
                    continue;
                }
                world.set_block(bx, by, bz, crate::block::AIR);
                if crate::block::is_plant(world.get_block(bx, by + 1, bz)) {
                    world.set_block(bx, by + 1, bz, crate::block::AIR);
                }
            }
        }
    }
    let pp = player.pos + Vec3::new(0.0, 0.9, 0.0);
    let dp = pp.distance(c);
    if dp < 6.0 {
        let k = 1.0 - dp / 6.0;
        player.damage(k * 12.0);
        let away = Vec3::new(pp.x - c.x, 0.0, pp.z - c.z).normalize_or_zero();
        player.vel += away * (10.0 * k) + Vec3::new(0.0, 6.0 * k, 0.0);
    }
    for m in mobs.iter_mut() {
        if m.health <= 0.0 {
            continue;
        }
        let mp = m.pos + Vec3::new(0.0, 0.7, 0.0);
        let dm = mp.distance(c);
        if dm < 5.0 {
            let k = 1.0 - dm / 5.0;
            m.health -= k * 16.0;
            m.hurt_timer = 0.35;
            let away = Vec3::new(mp.x - c.x, 0.0, mp.z - c.z).normalize_or_zero();
            m.vel += away * (8.0 * k) + Vec3::new(0.0, 4.5 * k, 0.0);
        }
    }
}

/// Advance all mobs, handle AI, arrows and explosions. Returns (kind, position) of mobs that died.
pub fn update_mobs(world: &mut World, mobs: &mut Vec<Mob>, player: &mut Player, arrows: &mut Vec<Arrow>, dt: f32, rng: &mut Rng) -> MobTick {
    let player_feet = player.pos;
    let player_eye = player.eye();
    let daylight = world.daylight();
    let mut blasts: Vec<Vec3> = Vec::new();
    let mut arrow_shots: Vec<Vec3> = Vec::new();
    let mut hisses: Vec<Vec3> = Vec::new();
    let hostiles: Vec<(usize, Vec3)> = mobs
        .iter()
        .enumerate()
        .filter(|(_, x)| x.kind.hostile() && x.health > 0.0)
        .map(|(i, x)| (i, x.pos))
        .collect();
    let mut attacks: Vec<(usize, f32, Vec3)> = Vec::new();
    let tame_cats: Vec<Vec3> = mobs
        .iter()
        .filter(|m| m.kind == MobKind::Cat && m.tamed && !m.sitting)
        .map(|m| m.pos)
        .collect();

    for m in mobs.iter_mut() {
        m.anim_time += dt;
        m.hurt_timer = (m.hurt_timer - dt).max(0.0);
        m.attack_cooldown = (m.attack_cooldown - dt).max(0.0);
        m.flee_timer = (m.flee_timer - dt).max(0.0);
        m.shoot_timer = (m.shoot_timer - dt).max(0.0);
        m.leap_timer = (m.leap_timer - dt).max(0.0);
        if m.ridden {
            continue;
        }

        if m.kind == MobKind::EnderDragon {
            if m.health <= 0.0 {
                continue;
            }
            m.walking = true;
            m.walk_phase += dt * 7.0;
            let target = player_feet + Vec3::new(0.0, 5.5, 0.0);
            let to = target - m.pos;
            let dist = to.length().max(0.001);
            let dir = to / dist;
            let want = if dist > 10.0 {
                dir * m.kind.speed()
            } else if dist < 4.0 {
                -dir * 5.0
            } else {
                Vec3::new(-dir.z, 0.15, dir.x) * 6.0
            };
            let k = 1.0 - (-2.2 * dt).exp();
            m.vel += (want - m.vel) * k;
            m.pos += m.vel * dt;
            m.pos.y = m.pos.y.clamp(70.0, 124.0);
            let hv = (m.vel.x * m.vel.x + m.vel.z * m.vel.z).sqrt();
            if hv > 0.2 {
                let target_yaw = m.vel.x.atan2(m.vel.z);
                let mut diff = target_yaw - m.yaw;
                while diff > std::f32::consts::PI { diff -= std::f32::consts::TAU; }
                while diff < -std::f32::consts::PI { diff += std::f32::consts::TAU; }
                m.yaw += diff * (1.0 - (-4.0 * dt).exp());
            }
            let flat = Vec3::new(player_feet.x - m.pos.x, 0.0, player_feet.z - m.pos.z);
            let nd = flat.length();
            if nd < 4.5 && (player_feet.y + 0.9 - m.pos.y).abs() < 5.0 && m.attack_cooldown <= 0.0 && player.health > 0.0 {
                m.attack_cooldown = 1.0;
                player.damage(4.0);
                let push = flat.normalize_or_zero();
                player.vel += push * 7.0 + Vec3::new(0.0, 4.0, 0.0);
            }
            continue;
        }
        if m.kind == MobKind::Bat {
            if m.health <= 0.0 {
                continue;
            }
            // bats hover in 3D around their home: flap, pick waypoints, steer and dodge blocks;
            // when hit they dart away from the player for a few seconds
            m.walking = true;
            m.walk_phase += dt * 22.0;
            let fleeing = m.flee_timer > 0.0;
            m.wander_timer -= dt;
            if m.wander_timer <= 0.0 {
                m.wander_timer = 0.7 + rng.f32() * 1.5;
                if fleeing {
                    m.wander_dir = Vec3::new(m.pos.x - player_feet.x, 0.5, m.pos.z - player_feet.z).normalize_or_zero();
                } else {
                    let a = rng.f32() * std::f32::consts::TAU;
                    let pitch = (rng.f32() - 0.5) * 1.2;
                    m.wander_dir = Vec3::new(a.cos() * pitch.cos(), pitch.sin(), a.sin() * pitch.cos());
                }
            }
            let from_home = m.pos - m.home;
            if from_home.length() > 9.0 {
                m.wander_dir = (-from_home + Vec3::new(0.0, 0.5, 0.0)).normalize_or_zero();
            }
            let want = m.wander_dir * if fleeing { 5.2 } else { m.kind.speed() };
            let k = 1.0 - (-5.0 * dt).exp();
            m.vel += (want - m.vel) * k;
            let mut np = m.pos + m.vel * dt;
            // keep a vertical pocket around the home height so bats neither sink nor climb out
            let lo = m.home.y - 2.6;
            let hi = m.home.y + 3.6;
            if np.y < lo {
                np.y = lo;
                m.vel.y = m.vel.y.abs() * 0.6;
            } else if np.y > hi {
                np.y = hi;
                m.vel.y = -m.vel.y.abs() * 0.6;
            }
            let hits_solid = |p: Vec3| -> bool {
                let bx = p.x.floor() as i32;
                let bz = p.z.floor() as i32;
                let by = p.y.floor() as i32;
                is_solid(world.get_block(bx, by, bz)) || is_solid(world.get_block(bx, by + 1, bz))
            };
            if hits_solid(np) {
                np = m.pos + Vec3::new(0.0, m.vel.y * dt, 0.0);
                if hits_solid(np) {
                    np = m.pos;
                }
                m.wander_timer = 0.0;
            }
            m.pos = np;
            let hv = (m.vel.x * m.vel.x + m.vel.z * m.vel.z).sqrt();
            if hv > 0.15 {
                let target_yaw = m.vel.x.atan2(m.vel.z);
                let mut diff = target_yaw - m.yaw;
                while diff > std::f32::consts::PI {
                    diff -= std::f32::consts::TAU;
                }
                while diff < -std::f32::consts::PI {
                    diff += std::f32::consts::TAU;
                }
                m.yaw += diff * (1.0 - (-8.0 * dt).exp());
            }
            continue;
        }

        let hw = m.kind.half_width();
        let h = m.kind.height();
        let to_player = player_feet - m.pos;
        let horiz_dist = (to_player.x * to_player.x + to_player.z * to_player.z).sqrt();
        let in_water = liquid_at(world, m.pos + Vec3::new(0.0, 0.2, 0.0));

        let mut wish = Vec3::ZERO;
        let speed = m.kind.speed();
        // spiders are neutral in bright daylight until provoked (being hit sets flee_timer)
        let neutral = m.kind == MobKind::Spider && daylight > 0.45 && m.flee_timer <= 0.0;
        let aggressive = m.kind.hostile() && !neutral;

        if aggressive {
            // undead burn away in full daylight, but only when actually under the open sky
            if matches!(m.kind, MobKind::Zombie | MobKind::Skeleton)
                && daylight > 0.85
                && m.hurt_timer <= 0.0
                && world.exposed_to_sky(m.pos.x.floor() as i32, m.pos.y.floor() as i32, m.pos.z.floor() as i32)
            {
                m.health -= dt * 3.0;
                m.hurt_timer = 0.3;
            }
            if horiz_dist < 22.0 && to_player.y.abs() < 8.0 && player.health > 0.0 {
                let dir = Vec3::new(to_player.x, 0.0, to_player.z).normalize_or_zero();
                match m.kind {
                    MobKind::Skeleton => {
                        // keep a shooting distance: back off up close, hold ground at mid range
                        if horiz_dist < 6.0 {
                            wish = -dir;
                        } else if horiz_dist > 11.0 {
                            wish = dir;
                        }
                        if m.shoot_timer <= 0.0 && horiz_dist < 18.0 {
                            let eye = m.pos + Vec3::new(0.0, 1.55, 0.0);
                            // aim at the player's chest, raised by the drop the arrow will suffer
                            let t_flight = horiz_dist / 22.0;
                            let body = player_feet + Vec3::new(0.0, PLAYER_HEIGHT * 0.5, 0.0);
                            let aim = body + Vec3::new(0.0, 0.5 * 9.0 * t_flight * t_flight, 0.0) - eye;
                            let target_dir = aim.normalize_or_zero();
                            let clear = world
                                .raycast(eye, target_dir, horiz_dist)
                                .map_or(true, |hit| hit.dist >= horiz_dist - 0.8 || !crate::block::is_opaque(hit.id));
                            if clear && target_dir != Vec3::ZERO {
                                m.shoot_timer = 2.0;
                                let spread = (rng.f32() - 0.5) * 0.06;
                                let vdir = Vec3::new(target_dir.x + spread, target_dir.y, target_dir.z - spread).normalize_or_zero();
                                arrows.push(Arrow { pos: eye + vdir * 0.6, vel: vdir * 22.0, damage: 2.5, life: 6.0, friendly: false });
                                arrow_shots.push(eye + vdir * 0.6);
                                m.attack_cooldown = 0.25;
                            }
                        }
                    }
                    MobKind::IceWraith => {
                        if horiz_dist < 6.0 {
                            wish = -dir;
                        } else if horiz_dist > 11.0 {
                            wish = dir;
                        }
                        if m.shoot_timer <= 0.0 && horiz_dist < 18.0 {
                            let eye = m.pos + Vec3::new(0.0, 1.7, 0.0);
                            let t_flight = horiz_dist / 19.0;
                            let body = player_feet + Vec3::new(0.0, PLAYER_HEIGHT * 0.5, 0.0);
                            let aim = body + Vec3::new(0.0, 0.5 * 9.0 * t_flight * t_flight, 0.0) - eye;
                            let target_dir = aim.normalize_or_zero();
                            let clear = world
                                .raycast(eye, target_dir, horiz_dist)
                                .map_or(true, |hit| hit.dist >= horiz_dist - 0.8 || !crate::block::is_opaque(hit.id));
                            if clear && target_dir != Vec3::ZERO {
                                m.shoot_timer = 2.4;
                                arrows.push(Arrow { pos: eye + target_dir * 0.5, vel: target_dir * 19.0, damage: 3.5, life: 6.0, friendly: false });
                                arrow_shots.push(eye + target_dir * 0.5);
                                m.attack_cooldown = 0.25;
                            }
                        }
                    }
                    MobKind::CrystalWarden => {
                        if horiz_dist > 2.0 {
                            wish = dir;
                        }
                        if m.shoot_timer <= 0.0 && horiz_dist < 22.0 {
                            let eye = m.pos + Vec3::new(0.0, 2.3, 0.0);
                            let t_flight = horiz_dist / 20.0;
                            let body = player_feet + Vec3::new(0.0, PLAYER_HEIGHT * 0.5, 0.0);
                            let base = (body + Vec3::new(0.0, 0.5 * 9.0 * t_flight * t_flight, 0.0) - eye).normalize_or_zero();
                            if base != Vec3::ZERO {
                                m.shoot_timer = 3.6;
                                let side = Vec3::new(-base.z, 0.0, base.x).normalize_or_zero();
                                for k in [-1.0f32, 0.0, 1.0] {
                                    let vdir = (base + side * (0.16 * k) + Vec3::new(0.0, 0.04 * k.abs(), 0.0)).normalize_or_zero();
                                    arrows.push(Arrow { pos: eye + vdir * 0.8, vel: vdir * 20.0, damage: 3.0, life: 5.5, friendly: false });
                                }
                                arrow_shots.push(eye + base * 0.8);
                            }
                        }
                        if horiz_dist < 2.6 && to_player.y.abs() < 3.2 && m.attack_cooldown <= 0.0 {
                            m.attack_cooldown = 1.3;
                            player.damage(8.0);
                            player.vel += dir * 8.0 + Vec3::new(0.0, 5.0, 0.0);
                            m.hurt_timer = 0.15;
                        }
                    }
                    MobKind::FrostTitan => {
                        if horiz_dist > 2.2 {
                            wish = dir;
                        }
                        if m.shoot_timer <= 0.0 && horiz_dist < 6.5 && to_player.y.abs() < 4.0 && player.health > 0.0 {
                            m.shoot_timer = 4.0;
                            player.damage(5.0);
                            player.vel += dir * 11.0 + Vec3::new(0.0, 6.0, 0.0);
                            blasts.push(m.pos + Vec3::new(0.0, 0.3, 0.0));
                            m.hurt_timer = 0.2;
                        }
                        if horiz_dist < 2.9 && to_player.y.abs() < 3.6 && m.attack_cooldown <= 0.0 {
                            m.attack_cooldown = 1.6;
                            player.damage(9.0);
                            player.vel += dir * 10.0 + Vec3::new(0.0, 6.0, 0.0);
                            m.hurt_timer = 0.15;
                        }
                    }
                    MobKind::SkyWarden => {
                        if horiz_dist > 2.2 {
                            wish = dir;
                        }
                        if m.shoot_timer <= 0.0 && horiz_dist < 24.0 {
                            let eye = m.pos + Vec3::new(0.0, 2.2, 0.0);
                            let t_flight = horiz_dist / 21.0;
                            let body = player_feet + Vec3::new(0.0, PLAYER_HEIGHT * 0.5, 0.0);
                            let base = (body + Vec3::new(0.0, 0.5 * 9.0 * t_flight * t_flight, 0.0) - eye).normalize_or_zero();
                            if base != Vec3::ZERO {
                                m.shoot_timer = 3.2;
                                let side = Vec3::new(-base.z, 0.0, base.x).normalize_or_zero();
                                for k in [-1.0f32, 0.0, 1.0] {
                                    let vdir = (base + side * (0.15 * k)).normalize_or_zero();
                                    arrows.push(Arrow { pos: eye + vdir * 0.8, vel: vdir * 21.0, damage: 4.0, life: 5.5, friendly: false });
                                }
                                arrow_shots.push(eye + base * 0.8);
                            }
                        }
                        if horiz_dist < 2.6 && to_player.y.abs() < 3.2 && m.attack_cooldown <= 0.0 {
                            m.attack_cooldown = 1.3;
                            player.damage(9.0);
                            player.vel += dir * 9.0 + Vec3::new(0.0, 5.5, 0.0);
                            m.hurt_timer = 0.15;
                        }
                    }
                    MobKind::Lich => {
                        if horiz_dist < 7.0 {
                            wish = -dir;
                        } else if horiz_dist > 13.0 {
                            wish = dir;
                        }
                        if m.shoot_timer <= 0.0 && horiz_dist < 22.0 {
                            let eye = m.pos + Vec3::new(0.0, 1.8, 0.0);
                            let t_flight = horiz_dist / 18.0;
                            let body = player_feet + Vec3::new(0.0, PLAYER_HEIGHT * 0.5, 0.0);
                            let base = (body + Vec3::new(0.0, 0.5 * 9.0 * t_flight * t_flight, 0.0) - eye).normalize_or_zero();
                            if base != Vec3::ZERO {
                                m.shoot_timer = 2.4;
                                let side = Vec3::new(-base.z, 0.0, base.x).normalize_or_zero();
                                for k in [-1.0f32, 1.0] {
                                    let vdir = (base + side * (0.14 * k)).normalize_or_zero();
                                    arrows.push(Arrow { pos: eye + vdir * 0.7, vel: vdir * 18.0, damage: 4.0, life: 6.0, friendly: false });
                                }
                                arrow_shots.push(eye + base * 0.7);
                            }
                        }
                        if horiz_dist < 2.4 && to_player.y.abs() < 3.0 && m.attack_cooldown <= 0.0 {
                            m.attack_cooldown = 1.2;
                            player.damage(6.0);
                            player.vel += dir * 5.0 + Vec3::new(0.0, 3.5, 0.0);
                            m.hurt_timer = 0.15;
                        }
                    }
                    MobKind::ArenaChampion => {
                        if horiz_dist > 1.6 {
                            wish = dir;
                        }
                        if m.leap_timer <= 0.0 && m.on_ground && (3.0..8.5).contains(&horiz_dist) {
                            m.leap_timer = 2.6;
                            m.vel.y = 7.4;
                            m.vel.x += dir.x * 8.0;
                            m.vel.z += dir.z * 8.0;
                        }
                        if horiz_dist < 2.4 && to_player.y.abs() < 2.6 && m.attack_cooldown <= 0.0 {
                            m.attack_cooldown = 0.75;
                            player.damage(7.0);
                            player.vel += dir * 7.5 + Vec3::new(0.0, 4.5, 0.0);
                            m.hurt_timer = 0.15;
                        }
                    }
                    MobKind::Creeper => {
                        let fleeing_cat = tame_cats
                            .iter()
                            .find(|c| c.distance(m.pos) < 6.0)
                            .map(|c| Vec3::new(m.pos.x - c.x, 0.0, m.pos.z - c.z).normalize_or_zero());
                        if let Some(away) = fleeing_cat {
                            wish = away;
                            m.fuse = 0.0;
                        } else {
                        if horiz_dist > 1.2 {
                            wish = dir;
                        }
                        let fusing = horiz_dist < 2.6 && to_player.y.abs() < 3.0;
                        if fusing {
                            let was_fusing = m.fuse > 0.0;
                            m.fuse += dt;
                            if !was_fusing {
                                hisses.push(m.pos + Vec3::new(0.0, 0.9, 0.0));
                            }
                            if m.fuse >= 1.5 && m.health > 0.0 {
                                m.health = 0.0;
                                blasts.push(m.pos + Vec3::new(0.0, 0.9, 0.0));
                            }
                        } else {
                            m.fuse = (m.fuse - dt * 0.6).max(0.0);
                            if m.fuse > 0.0 {
                                wish *= 0.4;
                            }
                        }
                        }
                    }
                    _ => {
                        // zombie and daytime-provoked spider: melee chase
                        if horiz_dist > 0.8 {
                            wish = dir;
                        }
                        if m.kind == MobKind::Spider && m.on_ground && m.leap_timer <= 0.0 && (2.2..6.0).contains(&horiz_dist) {
                            // pounce at the player
                            m.leap_timer = 1.6;
                            m.vel.y = 7.6;
                            m.vel.x += dir.x * 6.5;
                            m.vel.z += dir.z * 6.5;
                        }
                        let reach = match m.kind {
                            MobKind::Spider => 1.7,
                            MobKind::AncientGolem => 2.6,
                            MobKind::Raider => 1.8,
                            MobKind::Scorpion => 1.5,
                            MobKind::CrystalCrawler => 1.8,
                            MobKind::CaveBrute => 2.1,
                            _ => 1.5,
                        };
                        if horiz_dist < reach && to_player.y.abs() < 2.4 && m.attack_cooldown <= 0.0 {
                            m.attack_cooldown = match m.kind {
                                MobKind::Spider => 0.8,
                                MobKind::AncientGolem => 1.4,
                                MobKind::Raider => 0.9,
                                MobKind::Scorpion => 0.65,
                                MobKind::CrystalCrawler => 0.9,
                                MobKind::CaveBrute => 1.15,
                                _ => 1.0,
                            };
                            player.damage(match m.kind {
                                MobKind::AncientGolem => 7.0,
                                MobKind::Raider => 3.0,
                                MobKind::Scorpion => 2.5,
                                MobKind::CrystalCrawler => 3.5,
                                MobKind::CaveBrute => 5.5,
                                _ => 2.0,
                            });
                            let kb = match m.kind {
                                MobKind::AncientGolem => 9.0,
                                MobKind::Scorpion => 3.5,
                                MobKind::CrystalCrawler => 5.0,
                                MobKind::CaveBrute => 7.0,
                                _ => 4.5,
                            };
                            let up = match m.kind {
                                MobKind::AncientGolem => 5.5,
                                MobKind::Scorpion => 2.6,
                                MobKind::CrystalCrawler => 3.2,
                                MobKind::CaveBrute => 4.0,
                                _ => 3.2,
                            };
                            player.vel += dir * kb + Vec3::new(0.0, up, 0.0);
                            m.hurt_timer = 0.15;
                        }
                    }
                }
            } else {
                // idle wander
                m.fuse = (m.fuse - dt).max(0.0);
                m.wander_timer -= dt;
                if m.wander_timer <= 0.0 {
                    m.wander_timer = 2.0 + rng.f32() * 4.0;
                    let a = rng.f32() * std::f32::consts::TAU;
                    if rng.f32() < 0.5 {
                        m.wander_dir = Vec3::ZERO;
                    } else {
                        m.wander_dir = Vec3::new(a.cos(), 0.0, a.sin());
                    }
                }
                wish = m.wander_dir;
            }
            // spiders crawl straight up walls that block their path
            if m.kind == MobKind::Spider && wish.length_squared() > 0.1 {
                let fx = m.pos.x + wish.x * (hw + 0.35);
                let fz = m.pos.z + wish.z * (hw + 0.35);
                let (bx, bz) = (fx.floor() as i32, fz.floor() as i32);
                if is_solid(world.get_block(bx, (m.pos.y + 0.4).floor() as i32, bz))
                    || is_solid(world.get_block(bx, (m.pos.y + 0.9).floor() as i32, bz))
                {
                    m.vel.y = 2.8;
                }
            }
        } else if m.kind == MobKind::Wolf && m.tamed {
            // tamed wolf: guard the player from nearby hostiles, otherwise follow them
            if m.sitting {
                wish = Vec3::ZERO;
            } else {
            let mut target: Option<(usize, Vec3)> = None;
            let mut best = 12.0f32;
            for &(hi, hp) in &hostiles {
                let d = hp.distance(m.pos);
                if d < best {
                    best = d;
                    target = Some((hi, hp));
                }
            }
            if let Some((ti, tp)) = target {
                wish = if best > 1.3 {
                    Vec3::new(tp.x - m.pos.x, 0.0, tp.z - m.pos.z).normalize_or_zero()
                } else {
                    Vec3::ZERO
                };
                if best < 1.9 && m.attack_cooldown <= 0.0 {
                    m.attack_cooldown = 0.8;
                    attacks.push((ti, 2.0, m.pos));
                }
            } else if horiz_dist > 4.5 {
                wish = Vec3::new(to_player.x, 0.0, to_player.z).normalize_or_zero();
            } else {
                m.wander_timer -= dt;
                if m.wander_timer <= 0.0 {
                    m.wander_timer = 2.0 + rng.f32() * 4.0;
                    let a = rng.f32() * std::f32::consts::TAU;
                    m.wander_dir = if rng.f32() < 0.5 { Vec3::ZERO } else { Vec3::new(a.cos(), 0.0, a.sin()) };
                }
                wish = m.wander_dir;
            }
            }
        } else if m.kind == MobKind::Cat && m.tamed {
            // tamed cat: follows the player closely; sitting cats stay put
            if !m.sitting && horiz_dist > 3.0 {
                wish = Vec3::new(to_player.x, 0.0, to_player.z).normalize_or_zero();
            } else {
                m.wander_timer -= dt;
                if m.wander_timer <= 0.0 {
                    m.wander_timer = 2.5 + rng.f32() * 4.0;
                    let a = rng.f32() * std::f32::consts::TAU;
                    m.wander_dir = if rng.f32() < 0.5 { Vec3::ZERO } else { Vec3::new(a.cos(), 0.0, a.sin()) * 0.5 };
                }
                wish = m.wander_dir;
            }
        } else if m.kind == MobKind::Parrot && m.tamed {
            // tamed parrot: flutters after the player; sitting parrots stay put
            if !m.sitting && horiz_dist > 2.6 {
                wish = Vec3::new(to_player.x, 0.0, to_player.z).normalize_or_zero();
                if to_player.y > 1.5 && m.on_ground {
                    m.vel.y = 5.5;
                }
            } else {
                m.wander_timer -= dt;
                if m.wander_timer <= 0.0 {
                    m.wander_timer = 2.0 + rng.f32() * 3.0;
                    let a = rng.f32() * std::f32::consts::TAU;
                    m.wander_dir = if rng.f32() < 0.5 { Vec3::ZERO } else { Vec3::new(a.cos(), 0.0, a.sin()) * 0.5 };
                }
                wish = m.wander_dir;
            }
        } else if m.kind == MobKind::IronGolem {
            // village guardian: attack hostiles around its home, otherwise patrol near home
            let mut target: Option<(usize, Vec3)> = None;
            let mut best = 16.0f32;
            for &(hi, hp) in &hostiles {
                let dh = (hp.x - m.home.x).abs().max((hp.z - m.home.z).abs());
                let d = hp.distance(m.pos);
                if dh < 16.0 && d < best {
                    best = d;
                    target = Some((hi, hp));
                }
            }
            if let Some((ti, tp)) = target {
                wish = if best > 1.6 {
                    Vec3::new(tp.x - m.pos.x, 0.0, tp.z - m.pos.z).normalize_or_zero()
                } else {
                    Vec3::ZERO
                };
                if best < 2.2 && m.attack_cooldown <= 0.0 {
                    m.attack_cooldown = 1.2;
                    attacks.push((ti, 6.0, m.pos));
                }
            } else {
                let from_home = m.pos - m.home;
                let dh = (from_home.x * from_home.x + from_home.z * from_home.z).sqrt();
                if dh > 6.0 {
                    wish = Vec3::new(-from_home.x, 0.0, -from_home.z).normalize_or_zero();
                } else {
                    m.wander_timer -= dt;
                    if m.wander_timer <= 0.0 {
                        m.wander_timer = 3.0 + rng.f32() * 4.0;
                        let a = rng.f32() * std::f32::consts::TAU;
                        m.wander_dir = if rng.f32() < 0.5 { Vec3::ZERO } else { Vec3::new(a.cos(), 0.0, a.sin()) * 0.6 };
                    }
                    wish = m.wander_dir;
                }
            }
        } else {
            // passive animals (and daytime spiders): wander or flee when hurt
            if m.flee_timer > 0.0 {
                let away = Vec3::new(-to_player.x, 0.0, -to_player.z).normalize_or_zero();
                wish = away;
                m.flee_timer -= dt * 0.5;
            } else {
                m.wander_timer -= dt;
                if m.wander_timer <= 0.0 {
                    m.wander_timer = 2.5 + rng.f32() * 5.0;
                    if rng.f32() < 0.35 {
                        m.wander_dir = Vec3::ZERO;
                    } else {
                        let a = rng.f32() * std::f32::consts::TAU;
                        m.wander_dir = Vec3::new(a.cos(), 0.0, a.sin());
                    }
                }
                wish = m.wander_dir;
            }
        }

        let cur_speed = if m.flee_timer > 0.0 { speed * 2.2 } else { speed };
        let target_vel = wish * cur_speed;
        let k = 1.0 - (-8.0 * dt).exp();
        m.vel.x += (target_vel.x - m.vel.x) * k;
        m.vel.z += (target_vel.z - m.vel.z) * k;

        if in_water {
            m.vel.y += (2.2 - m.vel.y) * (1.0 - (-4.0 * dt).exp());
        } else {
            m.vel.y = (m.vel.y - 28.0 * dt).max(-50.0);
        }

        // rotate toward movement / target
        let look = if wish.length_squared() > 0.01 {
            wish
        } else if aggressive && horiz_dist < 22.0 {
            Vec3::new(to_player.x, 0.0, to_player.z)
        } else {
            Vec3::ZERO
        };
        if look.length_squared() > 0.001 {
            let target_yaw = look.x.atan2(look.z);
            let mut diff = target_yaw - m.yaw;
            while diff > std::f32::consts::PI {
                diff -= std::f32::consts::TAU;
            }
            while diff < -std::f32::consts::PI {
                diff += std::f32::consts::TAU;
            }
            m.yaw += diff * (1.0 - (-6.0 * dt).exp());
        }

        let mut og = m.on_ground;
        move_mob(world, &mut m.pos, &mut m.vel, hw, h, dt, &mut og, true);
        m.on_ground = og;

        let hs = (m.vel.x * m.vel.x + m.vel.z * m.vel.z).sqrt();
        let blocked = hs < cur_speed * 0.25 && wish.length_squared() > 0.1;
        m.walking = hs > 0.25;
        if m.walking {
            m.walk_phase += dt * (4.0 + hs * 2.2);
        }
        if blocked {
            if aggressive && horiz_dist < 22.0 && m.kind != MobKind::Spider {
                // stuck against a wall: hop up a block
                if m.on_ground {
                    m.vel.y = 8.2;
                }
            } else if !aggressive {
                m.wander_timer = 0.0;
                if m.wander_dir.length_squared() > 0.0 {
                    // pick a fresh direction away from the obstacle
                    let a = m.yaw + std::f32::consts::FRAC_PI_2 + rng.f32() * std::f32::consts::PI;
                    m.wander_dir = Vec3::new(a.sin(), 0.0, a.cos());
                }
            }
        }
        if m.tamed && matches!(m.kind, MobKind::Wolf | MobKind::Cat | MobKind::Parrot) && !m.ridden && m.pos.distance(player_feet) > 12.0 {
            let a = rng.f32() * std::f32::consts::TAU;
            let d = 1.5 + rng.f32() * 2.0;
            let tx = (player_feet.x + a.cos() * d).floor() as i32;
            let tz = (player_feet.z + a.sin() * d).floor() as i32;
            if world.is_loaded(tx, tz) {
                if let Some(top) = world.highest_solid(tx, tz) {
                    m.pos = Vec3::new(tx as f32 + 0.5, top as f32 + 1.02, tz as f32 + 0.5);
                    m.vel = Vec3::ZERO;
                }
            }
        }
        if m.pos.y < -10.0 {
            m.health = 0.0;
        }
    }

    // wolf bites and golem punches land after the AI loop so no mob is borrowed twice
    for (ti, dmg, from) in attacks {
        if let Some(t) = mobs.get_mut(ti) {
            if t.health > 0.0 {
                t.health -= dmg;
                t.hurt_timer = 0.3;
                let dx = t.pos.x - from.x;
                let dz = t.pos.z - from.z;
                let l = (dx * dx + dz * dz).sqrt().max(0.001);
                t.vel.x += dx / l * 3.5;
                t.vel.z += dz / l * 3.5;
                t.vel.y += 2.5;
            }
        }
    }

    // creeper blasts touch the world and other mobs, so they are resolved after the AI loop
    let blast_positions = blasts.clone();
    for c in blasts {
        explode(world, mobs, player, c);
    }

    // collect loot info for mobs that died this tick
    let killed: Vec<(MobKind, Vec3)> = mobs.iter().filter(|m| m.health <= 0.0).map(|m| (m.kind, m.pos)).collect();
    // remove dead or far-away mobs
    mobs.retain(|m| {
        if m.health <= 0.0 {
            return false;
        }
        let d = m.pos.distance(player_feet);
        if m.kind.hostile() {
            d < 70.0
        } else {
            d < 96.0
        }
    });
    MobTick { killed, blasts: blast_positions, arrow_shots, hisses }
}

/// Ray vs expanded mob AABB. Returns distance if hit.
pub fn ray_mob(mob: &Mob, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<f32> {
    let hw = mob.kind.half_width() + 0.12;
    let h = mob.kind.height();
    let min = Vec3::new(mob.pos.x - hw, mob.pos.y, mob.pos.z - hw);
    let max = Vec3::new(mob.pos.x + hw, mob.pos.y + h, mob.pos.z + hw);
    let mut tmin = 0.0f32;
    let mut tmax = max_dist;
    for a in 0..3 {
        let o = origin[a];
        let d = dir[a];
        let lo = min[a];
        let hi = max[a];
        if d.abs() < 1e-6 {
            if o < lo || o > hi {
                return None;
            }
        } else {
            let mut t1 = (lo - o) / d;
            let mut t2 = (hi - o) / d;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    if tmin >= 0.0 && tmin <= max_dist {
        Some(tmin)
    } else {
        None
    }
}

/// Try to spawn mobs around the player. Returns number spawned this tick.
pub fn try_spawn(world: &World, mobs: &mut Vec<Mob>, player_pos: Vec3, rng: &mut Rng, initial: bool) -> usize {
    let mut passive = 0;
    let mut hostile = 0;
    for m in mobs.iter() {
        if m.kind.hostile() { hostile += 1; } else { passive += 1; }
    }
    let daylight = world.daylight();
    let mut spawned = 0;
    let attempts = if initial { 14 } else { 4 };
    for _ in 0..attempts {
        let want_hostile = if initial { false } else { rng.f32() < if daylight < 0.3 { 0.6 } else { 0.0 } };
        if want_hostile {
            if hostile >= 5 {
                continue;
            }
        } else if passive >= 9 {
            continue;
        }
        let (min_r, max_r) = if initial { (7.0, 22.0) } else if want_hostile { (14.0, 40.0) } else { (16.0, 44.0) };
        let ang = rng.f32() * std::f32::consts::TAU;
        let r = min_r + rng.f32() * (max_r - min_r);
        let x = player_pos.x.floor() as i32 + (ang.cos() * r) as i32;
        let z = player_pos.z.floor() as i32 + (ang.sin() * r) as i32;
        if !world.is_loaded(x, z) {
            continue;
        }
        let Some(top_y) = world.highest_solid(x, z) else { continue };
        if top_y <= crate::world::SEA_LEVEL || top_y >= 118 {
            continue;
        }
        // leaves and canopies hide the real floor from highest_solid: walk down to the first
        // standable surface (two blocks of air above a solid ground block) within a short reach
        let ground_ok = |g: u8| matches!(
            g,
            crate::block::GRASS | crate::block::DIRT | crate::block::SAND | crate::block::SNOW
                | crate::block::SAVANNA_GRASS | crate::block::PODZOL | crate::block::RED_SAND
        );
        let mut found = None;
        let mut gy = top_y;
        for _ in 0..24 {
            if gy <= crate::world::SEA_LEVEL {
                break;
            }
            let g = world.get_block(x, gy, z);
            if g != crate::block::AIR
                && !is_liquid(g)
                && (want_hostile || ground_ok(g))
                && world.get_block(x, gy + 1, z) == crate::block::AIR
                && world.get_block(x, gy + 2, z) == crate::block::AIR
            {
                found = Some((gy, g));
                break;
            }
            gy -= 1;
        }
        let Some((gy, ground)) = found else { continue };
        let kind = if want_hostile {
            // biome-flavoured hostiles plus the usual night mix
            use crate::world::Biome;
            let biome = world.column_info(x, z).biome;
            let roll = rng.f32();
            if matches!(biome, Biome::Desert | Biome::Badlands) && roll < 0.40 {
                MobKind::Scorpion
            } else if matches!(biome, Biome::Glacier | Biome::Snowy) && roll < 0.32 {
                MobKind::IceWraith
            } else if biome == Biome::CrystalFields && roll < 0.42 {
                MobKind::CrystalCrawler
            } else {
                // night spawn weights: zombies 4, skeletons 3, spiders 2, creepers 1
                match rng.int(10) {
                    0..=3 => MobKind::Zombie,
                    4..=6 => MobKind::Skeleton,
                    7..=8 => MobKind::Spider,
                    _ => MobKind::Creeper,
                }
            }
        } else {
            use crate::world::Biome;
            let biome = world.column_info(x, z).biome;
            let roll = rng.f32();
            if roll < 0.10 && matches!(biome, Biome::Jungle | Biome::BambooJungle | Biome::GoldenSteppe) {
                MobKind::Parrot
            } else if roll < 0.14 && matches!(biome, Biome::Forest | Biome::Taiga | Biome::Snowy | Biome::DarkForest | Biome::BirchGrove) {
                MobKind::Wolf
            } else if roll < 0.30 && matches!(biome, Biome::Plains | Biome::Savanna | Biome::Moor) {
                MobKind::Horse
            } else if roll < 0.40 && matches!(biome, Biome::Plains | Biome::Forest | Biome::FlowerMeadow | Biome::BirchGrove) {
                MobKind::Cat
            } else {
                match rng.int(3) {
                    0 => MobKind::Pig,
                    1 => MobKind::Sheep,
                    _ => MobKind::Cow,
                }
            }
        };
        if !want_hostile {
            // don't spawn passive mobs on snow/desert for sheep/pig realism is skipped; any grass is fine
            if ground == crate::block::SAND && kind != MobKind::Pig {
                continue;
            }
        }
        let pos = Vec3::new(x as f32 + 0.5, gy as f32 + 1.02, z as f32 + 0.5);
        let mut m = Mob::new(kind, pos);
        m.yaw = rng.f32() * std::f32::consts::TAU;
        mobs.push(m);
        if kind.hostile() { hostile += 1; } else { passive += 1; }
        spawned += 1;
    }
    spawned
}

/// Spawn one zombie beside a monster spawner block (dungeon spawners call this on a timer).
pub fn spawn_zombie_near(world: &World, mobs: &mut Vec<Mob>, rng: &mut Rng, cx: i32, cy: i32, cz: i32) -> bool {
    for _ in 0..12 {
        let dx = rng.int(5) - 2;
        let dz = rng.int(5) - 2;
        if dx == 0 && dz == 0 {
            continue;
        }
        let (x, z) = (cx + dx, cz + dz);
        for y in (cy - 1)..=(cy + 1) {
            let ground = world.get_block(x, y - 1, z);
            if is_solid(ground)
                && !is_liquid(ground)
                && world.get_block(x, y, z) == crate::block::AIR
                && world.get_block(x, y + 1, z) == crate::block::AIR
            {
                let mut m = Mob::new(MobKind::Zombie, Vec3::new(x as f32 + 0.5, y as f32 + 0.02, z as f32 + 0.5));
                m.yaw = rng.f32() * std::f32::consts::TAU;
                mobs.push(m);
                return true;
            }
        }
    }
    false
}

/// Spawn a cave dweller (a bat, or a hostile mob by the usual night weights) in a dark
/// underground pocket near the player. Returns true if something spawned.
/// Spawn a nether mob (zombie piglin or wither skeleton) on solid nether ground near the player.
pub fn try_spawn_nether(world: &World, mobs: &mut Vec<Mob>, player_pos: Vec3, rng: &mut Rng) -> bool {
    for _ in 0..12 {
        let a = rng.f32() * std::f32::consts::TAU;
        let dist = 8.0 + rng.f32() * 16.0;
        let x = (player_pos.x + a.cos() * dist).floor() as i32;
        let z = (player_pos.z + a.sin() * dist).floor() as i32;
        if !world.is_loaded(x, z) {
            continue;
        }
        let py = player_pos.y.floor() as i32;
        for dy in -6..=6 {
            let y = py + dy;
            if !(4..122).contains(&y) {
                continue;
            }
            let ground = world.get_block(x, y - 1, z);
            if world.get_block(x, y, z) == crate::block::AIR
                && world.get_block(x, y + 1, z) == crate::block::AIR
                && matches!(ground, crate::block::NETHERRACK | crate::block::SOUL_SAND | crate::block::NETHER_BRICK)
            {
                let kind = if rng.f32() < 0.6 { MobKind::Piglin } else { MobKind::WitherSkeleton };
                let mut m = Mob::new(kind, Vec3::new(x as f32 + 0.5, y as f32 + 0.02, z as f32 + 0.5));
                m.yaw = rng.f32() * std::f32::consts::TAU;
                mobs.push(m);
                return true;
            }
        }
    }
    false
}

pub fn try_spawn_cave(world: &World, mobs: &mut Vec<Mob>, player_pos: Vec3, rng: &mut Rng) -> bool {
    let hostile = mobs.iter().filter(|m| m.kind.hostile()).count();
    let bats = mobs.iter().filter(|m| m.kind == MobKind::Bat).count();
    if hostile >= 8 && bats >= 4 {
        return false;
    }
    let py = player_pos.y.floor() as i32;
    for _ in 0..6 {
        let ang = rng.f32() * std::f32::consts::TAU;
        let r = 8.0 + rng.f32() * 16.0;
        let x = player_pos.x.floor() as i32 + (ang.cos() * r) as i32;
        let z = player_pos.z.floor() as i32 + (ang.sin() * r) as i32;
        if !world.is_loaded(x, z) {
            continue;
        }
        // walk the player's vertical band (in a random order) to find an underground pocket:
        // two blocks of air over a solid floor with plenty of rock above (so it is a real cave)
        let off = rng.int(17);
        for k in 0..17 {
            let y = py - 8 + ((off + k) % 17);
            if !(6..=96).contains(&y) {
                continue;
            }
            let surf = world.column_info(x, z).height;
            if surf < y + 8 {
                continue;
            }
            let floor = world.get_block(x, y - 1, z);
            if !is_solid(floor) || is_liquid(floor) {
                continue;
            }
            if world.get_block(x, y, z) != crate::block::AIR || world.get_block(x, y + 1, z) != crate::block::AIR {
                continue;
            }
            let kind = if rng.f32() < 0.4 {
                if bats >= 4 {
                    continue;
                }
                MobKind::Bat
            } else {
                if hostile >= 8 {
                    continue;
                }
                if y <= 34 && rng.f32() < 0.16 {
                    MobKind::CaveBrute
                } else {
                    match rng.int(10) {
                        0..=3 => MobKind::Zombie,
                        4..=6 => MobKind::Skeleton,
                        7..=8 => MobKind::Spider,
                        _ => MobKind::Creeper,
                    }
                }
            };
            let mut m = Mob::new(kind, Vec3::new(x as f32 + 0.5, y as f32 + 0.05, z as f32 + 0.5));
            m.yaw = rng.f32() * std::f32::consts::TAU;
            if kind == MobKind::Bat {
                m.pos.y += 0.6;
                m.home = m.pos + Vec3::new(0.0, 0.8, 0.0);
            }
            mobs.push(m);
            return true;
        }
    }
    false
}

/// Spawn an Enderman on loaded End Stone near the player (End dimension).
pub fn try_spawn_end(world: &World, mobs: &mut Vec<Mob>, player_pos: Vec3, rng: &mut Rng) -> bool {
    let endermen = mobs.iter().filter(|m| m.kind == MobKind::Enderman).count();
    if endermen >= 6 {
        return false;
    }
    for _ in 0..12 {
        let a = rng.f32() * std::f32::consts::TAU;
        let d = 10.0 + rng.f32() * 22.0;
        let x = player_pos.x.floor() as i32 + (a.cos() * d) as i32;
        let z = player_pos.z.floor() as i32 + (a.sin() * d) as i32;
        if !world.is_loaded(x, z) {
            continue;
        }
        let Some(top) = world.highest_solid(x, z) else { continue };
        if world.get_block(x, top, z) != crate::block::END_STONE {
            continue;
        }
        if world.get_block(x, top + 1, z) != crate::block::AIR || world.get_block(x, top + 2, z) != crate::block::AIR {
            continue;
        }
        let mut m = Mob::new(MobKind::Enderman, Vec3::new(x as f32 + 0.5, top as f32 + 1.02, z as f32 + 0.5));
        m.yaw = rng.f32() * std::f32::consts::TAU;
        mobs.push(m);
        return true;
    }
    false
}

/// Build vertices/indices for all mobs into the shared dynamic buffers.
/// One mob-local box: size around `center`, rotated around `pivot` by rx (pitch), ry (yaw)
/// and rz (roll), then yawed into the world and translated to `base`.
#[allow(clippy::too_many_arguments)]
fn push_cat_box(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    base: Vec3,
    yaw: f32,
    center: [f32; 3],
    size: [f32; 3],
    tile: u8,
    pivot: [f32; 3],
    rx: f32,
    ry: f32,
    rz: f32,
    bright: f32,
) {
    let (sin_y, cos_y) = yaw.sin_cos();
    let (sx, cx) = rx.sin_cos();
    let (sy, cy) = ry.sin_cos();
    let (sz, cz) = rz.sin_cos();
    for d in 0..6 {
        let corners = CORNERS[d];
        let uv_set = if d == 2 || d == 3 { FLAT_UV } else { SIDE_UV };
        let start = verts.len() as u32;
        if start + 4 > 65000 {
            return;
        }
        for k in 0..4 {
            let c = corners[k];
            let mut lx = center[0] + (c[0] as f32 - 0.5) * size[0];
            let mut ly = center[1] + (c[1] as f32 - 0.5) * size[1];
            let mut lz = center[2] + (c[2] as f32 - 0.5) * size[2];
            // rotate around the pivot: roll (z), then pitch (x), then yaw (y)
            if rz != 0.0 {
                let dx = lx - pivot[0];
                let dy = ly - pivot[1];
                lx = pivot[0] + dx * cz - dy * sz;
                ly = pivot[1] + dx * sz + dy * cz;
            }
            if rx != 0.0 {
                let dy = ly - pivot[1];
                let dz = lz - pivot[2];
                ly = pivot[1] + dy * cx - dz * sx;
                lz = pivot[2] + dy * sx + dz * cx;
            }
            if ry != 0.0 {
                let dx = lx - pivot[0];
                let dz = lz - pivot[2];
                lx = pivot[0] + dx * cy + dz * sy;
                lz = pivot[2] - dx * sy + dz * cy;
            }
            let wx = lx * cos_y + lz * sin_y;
            let wz = -lx * sin_y + lz * cos_y;
            verts.push(Vertex {
                pos: [base.x + wx, base.y + ly, base.z + wz],
                uv: tile_uv(tile, uv_set[k][0], uv_set[k][1]),
                light: FACE_SHADE[d] * bright,
                wave: 0.0,
                sky: 1.0,
                blk: 0.0,
            });
        }
        indices.extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
    }
}

/// Cat / fox head group: head, white muzzle, nose, eyes, cheek fluff and twitching ears.
/// `look_yaw` turns the head around the neck, `nod` pitches it, `flick` twitches the ears.
#[allow(clippy::too_many_arguments)]
fn push_cat_head(
    verts: &mut Vec<Vertex>,
    indices: &mut Vec<u32>,
    base: Vec3,
    yaw: f32,
    center: [f32; 3],
    look_yaw: f32,
    nod: f32,
    flick: &dyn Fn(f32) -> f32,
    orange: u8,
    white: u8,
    dark: u8,
    bright: f32,
) {
    let neck = [center[0], center[1] - 0.12, center[2] - 0.16];
    let mut part = |off: [f32; 3], size: [f32; 3], tile: u8, rx: f32, ry: f32, rz: f32, pivot: [f32; 3]| {
        push_cat_box(
            verts, indices, base, yaw,
            [center[0] + off[0], center[1] + off[1], center[2] + off[2]],
            size, tile, pivot, rx, ry, rz, bright,
        );
    };
    // head block
    part([0.0, 0.0, 0.0], [0.32, 0.28, 0.28], orange, nod, look_yaw, 0.0, neck);
    // white muzzle and dark nose
    part([0.0, -0.06, 0.17], [0.17, 0.13, 0.12], white, nod, look_yaw, 0.0, neck);
    part([0.0, -0.02, 0.24], [0.07, 0.055, 0.045], dark, nod, look_yaw, 0.0, neck);
    // eyes
    part([-0.10, 0.05, 0.145], [0.05, 0.065, 0.03], dark, nod, look_yaw, 0.0, neck);
    part([0.10, 0.05, 0.145], [0.05, 0.065, 0.03], dark, nod, look_yaw, 0.0, neck);
    // cheek fluff
    part([-0.185, -0.045, 0.01], [0.06, 0.12, 0.14], orange, nod, look_yaw, 0.0, neck);
    part([0.185, -0.045, 0.01], [0.06, 0.12, 0.14], orange, nod, look_yaw, 0.0, neck);
    // ears: orange base + dark tip, each twitching independently
    let fl = flick(0.0);
    let fr = flick(2.3);
    let ear_l = [center[0] - 0.11, center[1] + 0.06, center[2] - 0.05];
    let ear_r = [center[0] + 0.11, center[1] + 0.06, center[2] - 0.05];
    part([-0.11, 0.20, -0.05], [0.10, 0.15, 0.06], orange, nod, look_yaw, 0.16 + fl, ear_l);
    part([-0.115, 0.285, -0.05], [0.06, 0.09, 0.05], dark, nod, look_yaw, 0.16 + fl, ear_l);
    part([0.11, 0.20, -0.05], [0.10, 0.15, 0.06], orange, nod, look_yaw, -0.16 - fr, ear_r);
    part([0.115, 0.285, -0.05], [0.06, 0.09, 0.05], dark, nod, look_yaw, -0.16 - fr, ear_r);
}

/// Fox-coloured cat with a lively procedural animation: walking legs with paws, body bob,
/// head look-around and nod, ear flicks, a three-segment wagging tail with a white tip, and a
/// proper sitting pose (haunches down, front legs straight, tail curled on the ground).
fn build_cat_mesh(m: &Mob, verts: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    use crate::atlas::t;
    let bright = if m.hurt_timer > 0.0 { 1.35 } else { 1.0 };
    let orange = t::WOOL_WHITE + 2;
    let white = t::WOOL_WHITE;
    let dark = t::WOOL_WHITE + 7;
    let base = m.pos;
    let yaw = m.yaw;
    let time = m.anim_time;
    let sitting = m.sitting;
    let walking = m.walking && !sitting;
    let ph = m.walk_phase;
    // idle head look-around, walking nod
    let look_yaw = if walking { 0.0 } else { (time * 0.55).sin() * 0.30 };
    let nod = if walking { (ph * 2.0).sin() * 0.05 } else { (time * 1.1).sin() * 0.02 };
    let flick = |off: f32| -> f32 {
        let a = (time * 0.7 + off).sin();
        if a > 0.92 { (a - 0.92) / 0.08 * 0.30 } else { 0.0 }
    };
    let wag = if sitting {
        (time * 1.5).sin() * 0.30
    } else {
        (time * (if walking { 3.2 } else { 2.0 })).sin() * (if walking { 0.42 } else { 0.26 })
    };
    if sitting {
        // haunches / upright torso, white chest
        let body_pivot = [0.0, 0.24, -0.15];
        push_cat_box(verts, indices, base, yaw, [0.0, 0.30, -0.10], [0.36, 0.44, 0.46], orange, body_pivot, -0.28, 0.0, 0.0, bright);
        push_cat_box(verts, indices, base, yaw, [0.0, 0.36, 0.15], [0.28, 0.34, 0.12], white, body_pivot, -0.28, 0.0, 0.0, bright);
        for sx in [-0.10f32, 0.10] {
            push_cat_box(verts, indices, base, yaw, [sx, 0.19, 0.20], [0.10, 0.38, 0.10], orange, [sx, 0.38, 0.20], 0.0, 0.0, 0.0, bright);
            push_cat_box(verts, indices, base, yaw, [sx, 0.035, 0.23], [0.11, 0.07, 0.14], dark, [sx, 0.38, 0.20], 0.0, 0.0, 0.0, bright);
        }
        for sx in [-0.18f32, 0.18] {
            push_cat_box(verts, indices, base, yaw, [sx, 0.12, -0.08], [0.10, 0.22, 0.30], orange, [sx, 0.20, -0.08], 0.0, 0.0, 0.0, bright);
            push_cat_box(verts, indices, base, yaw, [sx * 0.85, 0.04, 0.07], [0.10, 0.07, 0.15], dark, [sx, 0.20, -0.08], 0.0, 0.0, 0.0, bright);
        }
        let hb = (time * 1.1).sin() * 0.012;
        push_cat_head(verts, indices, base, yaw, [0.0, 0.62 + hb, 0.16], look_yaw, nod, &flick, orange, white, dark, bright);
        // curled tail resting on the ground, tip swaying
        let root = [0.14, 0.07, -0.30];
        let segs: [([f32; 3], [f32; 3], u8, f32); 3] = [
            ([0.17, 0.08, -0.30], [0.13, 0.13, 0.16], orange, 0.3),
            ([0.28, 0.07, -0.21], [0.13, 0.12, 0.16], orange, 0.6),
            ([0.34, 0.07, -0.07], [0.12, 0.11, 0.16], white, 1.0),
        ];
        for (c, s, tile, k) in segs {
            let cc = [c[0] + wag * 0.05 * k, c[1], c[2] + wag * 0.10 * k];
            push_cat_box(verts, indices, base, yaw, cc, s, tile, root, 0.0, wag * k, 0.0, bright);
        }
        return;
    }
    // ---- standing / walking pose ----
    let bob = if walking { (ph * 2.0).sin().abs() * 0.022 } else { (time * 1.3).sin() * 0.004 };
    push_cat_box(verts, indices, base, yaw, [0.0, 0.38 + bob, 0.0], [0.32, 0.28, 0.58], orange, [0.0, 1.0, 0.0], 0.0, 0.0, 0.0, bright);
    push_cat_box(verts, indices, base, yaw, [0.0, 0.35 + bob, 0.30], [0.26, 0.22, 0.08], white, [0.0, 1.0, 0.0], 0.0, 0.0, 0.0, bright);
    push_cat_head(verts, indices, base, yaw, [0.0, 0.60 + bob, 0.47], look_yaw, nod, &flick, orange, white, dark, bright);
    // legs with paws rotating around the hip, diagonal gait
    for (sx, sz, off) in [
        (-0.11f32, 0.20f32, 0.0f32),
        (0.11, -0.20, 0.0),
        (-0.11, -0.20, std::f32::consts::PI),
        (0.11, 0.20, std::f32::consts::PI),
    ] {
        let sw = if walking { (ph + off).sin() * 0.62 } else { 0.0 };
        let pivot = [sx, 0.27, sz];
        push_cat_box(verts, indices, base, yaw, [sx, 0.15, sz], [0.10, 0.28, 0.11], orange, pivot, sw, 0.0, 0.0, bright);
        push_cat_box(verts, indices, base, yaw, [sx, 0.04, sz + 0.02], [0.11, 0.07, 0.14], dark, pivot, sw, 0.0, 0.0, bright);
    }
    // fluffy raised tail: three segments, white tip, sways around the root
    let root = [0.0, 0.42, -0.28];
    let segs: [([f32; 3], [f32; 3], u8, f32); 3] = [
        ([0.0, 0.45 + bob, -0.36], [0.12, 0.12, 0.20], orange, 0.55),
        ([0.0, 0.51 + bob, -0.51], [0.13, 0.13, 0.20], orange, 0.85),
        ([0.0, 0.58 + bob, -0.64], [0.12, 0.12, 0.16], white, 1.15),
    ];
    for (c, s, tile, k) in segs {
        push_cat_box(verts, indices, base, yaw, c, s, tile, root, 0.0, wag * k, 0.0, bright);
    }
}

pub fn build_mob_mesh(mobs: &[Mob], verts: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    verts.clear();
    indices.clear();
    for m in mobs {
        if m.kind == MobKind::Cat {
            build_cat_mesh(m, verts, indices);
            continue;
        }
        let boxes = boxes_for(m.kind);
        let bob = if m.walking { (m.walk_phase * 2.0).sin().abs() * 0.02 } else { 0.0 };
        let sin_y = m.yaw.sin();
        let cos_y = m.yaw.cos();
        let hurt = m.hurt_timer > 0.0;
        // a fusing creeper swells up and flashes white faster and faster
        let fuse = if m.kind == MobKind::Creeper && m.fuse > 0.0 { (m.fuse / 1.5).clamp(0.0, 1.0) } else { 0.0 };
        let swell = 1.0 + fuse * 0.28;
        let bright = if fuse > 0.0 {
            let flash = ((m.fuse * 16.0).sin() * 0.5 + 0.5) * fuse;
            1.0 + 0.15 * fuse + flash * 1.1
        } else if hurt {
            1.35
        } else {
            1.0
        };
        for b in &boxes {
            let swing = if b.swing != 0 && m.walking {
                let ph = m.walk_phase + if b.swing == 1 { 0.0 } else { std::f32::consts::PI };
                ph.sin() * 0.55
            } else {
                0.0
            };
            let (cs, sn) = (swing.cos(), swing.sin());
            for d in 0..6 {
                let tile = if d == 4 { b.front.unwrap_or(b.tile) } else { b.tile };
                let corners = CORNERS[d];
                let uv_set = if d == 2 || d == 3 { FLAT_UV } else { SIDE_UV };
                let start = verts.len() as u32;
                if start + 4 > 65000 {
                    return;
                }
                for k in 0..4 {
                    let c = corners[k];
                    let mut lx = (b.cx + (c[0] as f32 - 0.5) * b.sx) * swell;
                    let mut ly = (b.cy + (c[1] as f32 - 0.5) * b.sy) * swell;
                    let mut lz = (b.cz + (c[2] as f32 - 0.5) * b.sz) * swell;
                    if swing != 0.0 {
                        // rotate around the X axis through the pivot at the leg top
                        let py = ly - b.pivot_y;
                        let pz = lz - b.cz;
                        ly = b.pivot_y + py * cs - pz * sn;
                        lz = b.cz + py * sn + pz * cs;
                    }
                    // rotate around Y by yaw and translate to world
                    let wx = lx * cos_y + lz * sin_y;
                    let wz = -lx * sin_y + lz * cos_y;
                    lx = m.pos.x + wx;
                    lz = m.pos.z + wz;
                    if b.swing == 0 {
                        ly += bob;
                    }
                    ly += m.pos.y;
                    verts.push(Vertex {
                        pos: [lx, ly, lz],
                        uv: tile_uv(tile, uv_set[k][0], uv_set[k][1]),
                        light: FACE_SHADE[d] * bright,
                        wave: 0.0,
                        sky: 1.0,
                        blk: 0.0,
                    });
                }
                indices.extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
            }
        }
    }
    let _ = (DIRS, def, PLAYER_HALF_WIDTH);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::GRASS;
    use crate::world::World;

    fn flat_world() -> World {
        let mut w = World::new(42);
        w.ensure_chunk(0, 0);
        w
    }

    /// Flat grass platform high above the terrain: predictable ground for AI tests.
    fn flat_arena() -> (World, i32) {
        let mut w = flat_world();
        for cz in 0..=1 {
            for cx in 0..=1 {
                w.ensure_chunk(cx, cz);
            }
        }
        let y = 100i32;
        for z in 0..24 {
            for x in 0..24 {
                w.set_block(x, y, z, crate::block::GRASS);
                for dy in 1..=6 {
                    w.set_block(x, y + dy, z, crate::block::AIR);
                }
            }
        }
        (w, y)
    }

    #[test]
    fn fox_cat_mesh_animates_standing_walking_and_sitting() {
        let pos = Vec3::new(4.0, 70.0, -3.0);
        let mut m = Mob::new(MobKind::Cat, pos);
        let mesh = |m: &Mob| {
            let mut v = Vec::new();
            let mut i = Vec::new();
            build_mob_mesh(std::slice::from_ref(m), &mut v, &mut i);
            assert!(!v.is_empty() && !i.is_empty(), "cat mesh is empty");
            assert!(v.iter().all(|x| x.pos.iter().all(|c| c.is_finite())), "non-finite vertex");
            assert!(v.iter().all(|x| x.uv[0] >= 0.0 && x.uv[0] <= 1.0 && x.uv[1] >= 0.0 && x.uv[1] <= 1.0));
            assert!(i.iter().all(|&k| (k as usize) < v.len()));
            // mesh stays local to the mob's feet (no wild offsets)
            for vx in &v {
                assert!((vx.pos[0] - pos.x).abs() < 1.0 && (vx.pos[2] - pos.z).abs() < 1.0);
                assert!(vx.pos[1] >= pos.y - 0.05 && vx.pos[1] <= pos.y + 1.2);
            }
            v
        };
        // idle: tail/head/ear animation changes vertices over time
        let idle_a = mesh(&m);
        m.anim_time = 2.4;
        let idle_b = mesh(&m);
        let max_move = idle_a.iter().zip(&idle_b).map(|(a, b)| (a.pos[1] - b.pos[1]).abs() + (a.pos[0] - b.pos[0]).abs()).fold(0.0f32, f32::max);
        assert!(max_move > 0.002, "idle cat must have living tail/head/ear animation");
        // walking: leg gait changes the pose between phases
        m.walking = true;
        m.walk_phase = 0.0;
        let walk_a = mesh(&m);
        m.walk_phase = 1.2;
        let walk_b = mesh(&m);
        let leg_delta = walk_a.iter().zip(&walk_b).take(800).map(|(a, b)| (a.pos[2] - b.pos[2]).abs()).fold(0.0f32, f32::max);
        assert!(leg_delta > 0.02, "walking cat legs should step");
        // sitting: distinct compact pose (front legs straight, tail on the ground)
        m.sitting = true;
        let sit = mesh(&m);
        let top = |v: &[Vertex]| v.iter().map(|x| x.pos[1]).fold(f32::MIN, f32::max);
        assert!(top(&walk_a) > pos.y + 0.75, "standing cat with ears should be tall");
        assert!(sit.len() != walk_a.len() || sit.iter().zip(&walk_a).any(|(a, b)| (a.pos[1] - b.pos[1]).abs() > 0.05), "sitting pose must differ from standing");
        // tail is lower to the ground when sitting
        let low_sit = sit.iter().filter(|v| v.pos[1] < pos.y + 0.12).count();
        let low_stand = walk_a.iter().filter(|v| v.pos[1] < pos.y + 0.12).count();
        assert!(low_sit > low_stand, "sitting cat should rest more of itself near the ground ({low_sit} vs {low_stand})");
    }

    #[test]
    fn mob_mesh_is_valid_for_all_kinds() {
        for kind in [MobKind::Pig, MobKind::Sheep, MobKind::Cow, MobKind::Zombie, MobKind::Skeleton, MobKind::Spider, MobKind::Creeper, MobKind::Bat] {
            let m = Mob::new(kind, Vec3::new(1.0, 70.0, 2.0));
            let mut v = Vec::new();
            let mut i = Vec::new();
            build_mob_mesh(&[m], &mut v, &mut i);
            let boxes = boxes_for(kind).len();
            assert_eq!(v.len(), boxes * 24);
            assert_eq!(i.len(), boxes * 36);
            assert!(v.iter().all(|x| x.pos.iter().all(|c| c.is_finite())));
            assert!(i.iter().all(|&x| (x as usize) < v.len()));
            assert!(v.iter().all(|x| x.uv[0] >= 0.0 && x.uv[0] <= 1.0 && x.uv[1] >= 0.0 && x.uv[1] <= 1.0));
        }
    }

    #[test]
    fn ray_hits_mob_box() {
        let m = Mob::new(MobKind::Cow, Vec3::new(0.0, 64.0, 0.0));
        let hit = ray_mob(&m, Vec3::new(0.0, 64.5, -4.0), Vec3::Z, 10.0);
        assert!(hit.is_some());
        let d = hit.unwrap();
        assert!(d > 2.0 && d < 4.0, "distance {d}");
        assert!(ray_mob(&m, Vec3::new(5.0, 64.5, -4.0), Vec3::Z, 10.0).is_none());
    }

    #[test]
    fn mob_lands_on_terrain_and_does_not_fall_through() {
        let mut world = flat_world();
        // pick a dry land column (rivers/lakes can flood arbitrary columns)
        let mut spot = None;
        'find: for z in (-48..=48).step_by(2) {
            for x in (-48..=48).step_by(2) {
                let c = world.column_info(x, z);
                if c.height > crate::world::SEA_LEVEL + 3
                    && !matches!(c.biome, crate::world::Biome::Ocean | crate::world::Biome::Beach)
                {
                    spot = Some((x, z, c.height));
                    break 'find;
                }
            }
        }
        let (sx, sz, col_h) = spot.expect("no dry land column near spawn");
        for dz in -1..=1 {
            for dx in -1..=1 {
                world.ensure_chunk((sx >> 4) + dx, (sz >> 4) + dz);
            }
        }
        let gy = world.highest_solid(sx, sz).unwrap_or(col_h);
        let mut mobs = vec![Mob::new(MobKind::Pig, Vec3::new(sx as f32 + 0.5, gy as f32 + 3.0, sz as f32 + 0.5))];
        let mut player = Player::new(Vec3::new(28.0, gy as f32 + 2.0, 28.0));
        let mut rng = Rng::new(7);
        let mut arrows = Vec::new();
        for _ in 0..180 {
            let _ = update_mobs(&mut world, &mut mobs, &mut player, &mut arrows, 1.0 / 60.0, &mut rng);
        }
        assert_eq!(mobs.len(), 1);
        assert!(mobs[0].on_ground, "mob should be standing, y={}", mobs[0].pos.y);
        assert!(mobs[0].pos.y >= gy as f32, "mob fell through floor: y={} ground={}", mobs[0].pos.y, gy);
    }

    #[test]
    fn zombie_chases_and_hits_player() {
        let mut world = flat_world();
        let gy = world.highest_solid(6, 6).unwrap_or(70);
        let mut mobs = vec![Mob::new(MobKind::Zombie, Vec3::new(6.5, gy as f32 + 1.05, 6.5))];
        let mut player = Player::new(Vec3::new(9.5, gy as f32 + 1.05, 6.5));
        let mut rng = Rng::new(9);
        let mut arrows = Vec::new();
        let hp0 = player.health;
        for _ in 0..240 {
            let _ = update_mobs(&mut world, &mut mobs, &mut player, &mut arrows, 1.0 / 60.0, &mut rng);
        }
        assert!(player.health < hp0, "zombie should have damaged the player (hp {} -> {})", hp0, player.health);
    }

    #[test]
    fn skeleton_shoots_arrows_that_hurt_player() {
        let (mut world, gy) = flat_arena();
        world.time = 0.75 * crate::world::DAY_LENGTH; // night: no daylight burning
        let mut mobs = vec![Mob::new(MobKind::Skeleton, Vec3::new(6.5, gy as f32 + 1.02, 6.5))];
        let mut player = Player::new(Vec3::new(14.5, gy as f32 + 1.02, 6.5));
        let mut rng = Rng::new(11);
        let mut arrows = Vec::new();
        let hp0 = player.health;
        let mut seen = 0usize;
        for _ in 0..300 {
            let _ = update_mobs(&mut world, &mut mobs, &mut player, &mut arrows, 1.0 / 60.0, &mut rng);
            update_arrows(&world, &mut arrows, &mut player, 1.0 / 60.0);
            seen = seen.max(arrows.len());
        }
        assert!(seen >= 1, "skeleton should have fired at least one arrow");
        assert!(player.health < hp0, "arrows should have hurt the player (hp {} -> {})", hp0, player.health);
        assert!(mobs.iter().any(|m| m.kind == MobKind::Skeleton && m.health > 0.0), "skeleton survives at night");
    }

    #[test]
    fn creeper_explodes_breaks_blocks_and_dies() {
        let (mut world, gy) = flat_arena();
        world.time = 0.75 * crate::world::DAY_LENGTH;
        let mut mobs = vec![Mob::new(MobKind::Creeper, Vec3::new(6.5, gy as f32 + 1.02, 6.5))];
        let mut player = Player::new(Vec3::new(8.5, gy as f32 + 1.02, 6.5));
        let mut rng = Rng::new(5);
        let mut arrows = Vec::new();
        let hp0 = player.health;
        let mut killed_kinds = Vec::new();
        for _ in 0..200 {
            let tick = update_mobs(&mut world, &mut mobs, &mut player, &mut arrows, 1.0 / 60.0, &mut rng);
            killed_kinds.extend(tick.killed.into_iter().map(|(k, _)| k));
        }
        assert!(killed_kinds.contains(&MobKind::Creeper), "creeper must die in its own blast");
        assert!(mobs.iter().all(|m| m.kind != MobKind::Creeper), "exploded creeper is removed");
        assert!(player.health < hp0, "blast should hurt a nearby player (hp {} -> {})", hp0, player.health);
        assert_eq!(world.get_block(6, gy, 6), crate::block::AIR, "blast must destroy ground blocks");
        // containers in blast range stay intact (nothing stored in them can be lost)
        world.set_block(15, gy + 1, 16, crate::block::CHEST);
        let mut mobs2 = vec![Mob::new(MobKind::Creeper, Vec3::new(16.5, gy as f32 + 1.02, 16.5))];
        let mut player2 = Player::new(Vec3::new(18.5, gy as f32 + 1.02, 16.5));
        for _ in 0..200 {
            let _ = update_mobs(&mut world, &mut mobs2, &mut player2, &mut arrows, 1.0 / 60.0, &mut rng);
        }
        assert!(mobs2.iter().all(|m| m.health <= 0.0), "second creeper must also explode");
        assert_eq!(world.get_block(16, gy, 16), crate::block::AIR, "second blast removes its ground");
        assert_eq!(world.get_block(15, gy + 1, 16), crate::block::CHEST, "chests are immune to blasts");
    }

    #[test]
    fn spider_is_neutral_by_day_and_attacks_when_provoked() {
        let (mut world, gy) = flat_arena();
        let mut spider = Mob::new(MobKind::Spider, Vec3::new(6.5, gy as f32 + 1.02, 6.5));
        spider.wander_timer = 100.0;
        spider.wander_dir = Vec3::ZERO;
        let mut mobs = vec![spider];
        let mut player = Player::new(Vec3::new(10.5, gy as f32 + 1.02, 6.5));
        let mut rng = Rng::new(13);
        let mut arrows = Vec::new();
        let hp0 = player.health;
        for _ in 0..90 {
            let _ = update_mobs(&mut world, &mut mobs, &mut player, &mut arrows, 1.0 / 60.0, &mut rng);
        }
        assert_eq!(player.health, hp0, "a spider must ignore the player in bright daylight");
        // provoke it (hitting a mob sets flee_timer)
        mobs[0].flee_timer = 12.0;
        let mut hit = false;
        for _ in 0..300 {
            let _ = update_mobs(&mut world, &mut mobs, &mut player, &mut arrows, 1.0 / 60.0, &mut rng);
            if player.health < hp0 {
                hit = true;
                break;
            }
        }
        assert!(hit, "a provoked spider must chase and bite the player");
    }

    #[test]
    fn bat_hovers_in_3d_around_home() {
        let (mut world, gy) = flat_arena();
        let mut bat = Mob::new(MobKind::Bat, Vec3::new(8.5, gy as f32 + 3.0, 8.5));
        bat.home = bat.pos;
        let home = bat.home;
        let mut mobs = vec![bat];
        let mut player = Player::new(Vec3::new(20.5, gy as f32 + 1.02, 20.5));
        let mut rng = Rng::new(21);
        let mut arrows = Vec::new();
        let mut max_horiz = 0.0f32;
        for _ in 0..240 {
            let _ = update_mobs(&mut world, &mut mobs, &mut player, &mut arrows, 1.0 / 60.0, &mut rng);
            if let Some(b) = mobs.first() {
                let d = Vec3::new(b.pos.x - home.x, 0.0, b.pos.z - home.z).length();
                max_horiz = max_horiz.max(d);
                assert!(b.pos.y >= home.y - 3.0 && b.pos.y <= home.y + 4.5, "bat left its height pocket: y={}", b.pos.y);
                assert!(d <= 11.0, "bat wandered too far from home: {d}");
            }
        }
        assert_eq!(mobs.len(), 1, "bat must survive");
        assert!(mobs[0].pos.y > gy as f32 + 1.5, "bat is not affected by gravity like a walking mob");
        assert!(max_horiz > 0.6, "bat should actually fly around (moved {max_horiz})");
    }

    #[test]
    fn sheltered_undead_do_not_burn_in_daylight() {
        let (mut world, gy) = flat_arena();
        // stone roof over the first skeleton; the second stands in the open
        for z in 4..=9 {
            for x in 4..=9 {
                world.set_block(x, gy + 5, z, crate::block::STONE);
            }
        }
        let mut a = Mob::new(MobKind::Skeleton, Vec3::new(6.5, gy as f32 + 1.02, 6.5));
        let mut b = Mob::new(MobKind::Skeleton, Vec3::new(16.5, gy as f32 + 1.02, 16.5));
        // keep both skeletons where they were placed: no shooting, no wandering, and a player
        // just far enough that the open-air one does not back away while testing the sun
        a.shoot_timer = 999.0;
        b.shoot_timer = 999.0;
        a.wander_timer = 999.0;
        b.wander_timer = 999.0;
        a.wander_dir = Vec3::ZERO;
        b.wander_dir = Vec3::ZERO;
        let mut mobs = vec![a, b];
        // player far away so neither skeleton sees, chases or backs out from under the roof
        let mut player = Player::new(Vec3::new(8.5, gy as f32 + 1.02, 60.0));
        let mut rng = Rng::new(4);
        let mut arrows = Vec::new();
        for _ in 0..240 {
            let _ = update_mobs(&mut world, &mut mobs, &mut player, &mut arrows, 1.0 / 60.0, &mut rng);
        }
        assert!(!world.exposed_to_sky(6, gy + 2, 6));
        assert!(world.exposed_to_sky(16, gy + 2, 16));
        let sheltered = mobs.iter().find(|m| m.pos.x < 10.0).expect("sheltered skeleton");
        assert!((sheltered.health - MobKind::Skeleton.max_health()).abs() < 1e-3, "roofed skeleton must not burn: {}", sheltered.health);
        let exposed = mobs.iter().find(|m| m.pos.x > 12.0);
        assert!(exposed.map_or(true, |m| m.health < MobKind::Skeleton.max_health()), "open-air skeleton burns at noon");
    }

    #[test]
    fn cave_spawner_finds_underground_pockets() {
        // real terrain: generate chunks around spawn, then ask the cave spawner for dwellers
        let mut w = World::new(42);
        for dz in -3..=3 {
            for dx in -3..=3 {
                w.ensure_chunk(dx, dz);
            }
        }
        // use a point deep underground near spawn as the player reference
        let p = Vec3::new(8.5, 20.0, 8.5);
        let mut mobs = Vec::new();
        let mut rng = Rng::new(77);
        let mut spawned = 0;
        for _ in 0..60 {
            if try_spawn_cave(&w, &mut mobs, p, &mut rng) {
                spawned += 1;
            }
        }
        assert!(spawned > 0, "cave spawner never found a pocket near the player");
        assert!(mobs.iter().any(|m| m.kind == MobKind::Bat) || mobs.iter().any(|m| m.kind.hostile()));
        for m in &mobs {
            // every cave spawn stands/hovers underground in a solid-floored pocket
            let (x, y, z) = (m.pos.x.floor() as i32, m.pos.y.floor() as i32, m.pos.z.floor() as i32);
            let surf = w.column_info(x, z).height;
            assert!(surf >= y + 6, "cave mob spawned too close to the surface at {x},{y},{z} (surface {surf})");
        }
    }

    #[test]
    fn new_kinds_roundtrip_through_saves() {
        for kind in [MobKind::Skeleton, MobKind::Spider, MobKind::Creeper] {
            let m = Mob::new(kind, Vec3::new(3.0, 70.0, -2.0));
            let mut out = Vec::new();
            MobSave::from_mob(&m).write(&mut out);
            let mut cur = crate::world::Cursor { data: &out, pos: 0 };
            let back = MobSave::read(&mut cur).expect("mob save read");
            let mob = back.into_mob();
            assert_eq!(mob.kind, kind);
            assert!((mob.health - kind.max_health()).abs() < 1e-4);
        }
    }

    #[test]
    fn spawns_find_ground() {
        let mut w = World::new(42);
        for dz in -3..=3 {
            for dx in -3..=3 {
                w.ensure_chunk(dx, dz);
            }
        }
        let mut mobs = Vec::new();
        let mut rng = Rng::new(123);
        let p = Vec3::new(8.0, 80.0, 8.0);
        let n = try_spawn(&w, &mut mobs, p, &mut rng, true);
        assert!(n > 0, "expected some initial passive spawns");
        assert!(mobs.iter().all(|m| !m.kind.hostile()));
        assert!(mobs.iter().all(|m| m.pos.y > 30.0));
        let _ = GRASS;
    }

    #[test]
    fn nether_mobs_roundtrip_and_spawn_in_the_nether() {
        use crate::world::{Dimension, World};
        for kind in [MobKind::Piglin, MobKind::WitherSkeleton] {
            assert!(kind.hostile());
            assert!(kind.max_health() >= 12.0);
            let m = Mob::new(kind, Vec3::new(1.0, 70.0, 2.0));
            let mut v = Vec::new();
            let mut i = Vec::new();
            build_mob_mesh(&[m], &mut v, &mut i);
            assert!(!v.is_empty() && !i.is_empty());
            // save roundtrip keeps the new kinds
            let mut out = Vec::new();
            MobSave { kind, pos: Vec3::new(2.0, 50.0, 3.0), yaw: 0.4, health: 9.0 }.write(&mut out);
            let mut c = crate::world::Cursor { data: &out, pos: 0 };
            let back = MobSave::read(&mut c).expect("roundtrip");
            assert_eq!(back.kind, kind);
            assert!((back.health - 9.0).abs() < 1e-5);
            // both have loot
            let mut rng = Rng::new(5);
            assert!(!crate::items::mob_loot(kind, &mut rng).is_empty());
        }
        // spawning finds solid nether ground near the arrival portal pocket
        let mut w = World::new_with_dimension(42, Dimension::Nether);
        let arrival = w.find_or_create_portal(2, 2);
        for dz in -1..=1 {
            for dx in -1..=1 {
                w.ensure_chunk((arrival.x.floor() as i32 >> 4) + dx, (arrival.z.floor() as i32 >> 4) + dz);
            }
        }
        let mut mobs: Vec<Mob> = Vec::new();
        let mut rng = Rng::new(99);
        let mut spawned = 0;
        for _ in 0..40 {
            if try_spawn_nether(&w, &mut mobs, arrival, &mut rng) {
                spawned += 1;
            }
        }
        assert!(spawned > 0, "expected nether mobs to spawn near the portal pocket");
        assert!(mobs.iter().all(|m| matches!(m.kind, MobKind::Piglin | MobKind::WitherSkeleton)));
    }


    #[test]
    fn friendly_arrows_skip_the_player() {
        let (mut w, gy) = flat_arena();
        let mut player = Player::new(Vec3::new(8.5, gy as f32 + 1.02, 6.5));
        let hp0 = player.health;
        // an arrow sitting right inside the player body
        let mut friendly = vec![Arrow { pos: player.pos + Vec3::new(0.0, 0.9, 0.0), vel: Vec3::ZERO, damage: 5.0, life: 2.0, friendly: true }];
        let _ = update_arrows(&w, &mut friendly, &mut player, 1.0 / 60.0);
        assert_eq!(player.health, hp0, "player arrows must not hurt the player");
        assert_eq!(friendly.len(), 1, "friendly arrow keeps flying");
        // legacy skeleton arrows still hit the player
        let mut hostile = vec![Arrow { pos: player.pos + Vec3::new(0.0, 0.9, 0.0), vel: Vec3::ZERO, damage: 2.5, life: 2.0, friendly: false }];
        let cues = update_arrows(&w, &mut hostile, &mut player, 1.0 / 60.0);
        assert!(player.health < hp0, "hostile arrow hits the player");
        assert!(hostile.is_empty());
        assert!(cues.iter().any(|c| c.player));
        let _ = &mut w;
    }


    #[test]
    fn new_mobs_mesh_save_and_stats() {
        for kind in [MobKind::Wolf, MobKind::IronGolem, MobKind::Horse] {
            assert!(!kind.hostile());
            assert!(kind.max_health() > 0.0);
            let m = Mob::new(kind, Vec3::new(2.0, 70.0, 3.0));
            let mut v = Vec::new();
            let mut i = Vec::new();
            build_mob_mesh(&[m], &mut v, &mut i);
            let boxes = boxes_for(kind).len();
            assert_eq!(v.len(), boxes * 24);
            assert_eq!(i.len(), boxes * 36);
            assert!(v.iter().all(|x| x.pos.iter().all(|c| c.is_finite())));
            // save roundtrip keeps the new kind ids
            let mut out = Vec::new();
            MobSave { kind, pos: Vec3::new(4.0, 60.0, -3.0), yaw: 0.7, health: 5.0 }.write(&mut out);
            let mut cur = crate::world::Cursor { data: &out, pos: 0 };
            let back = MobSave::read(&mut cur).expect("new mob save read");
            assert_eq!(back.kind, kind);
            let mob = back.into_mob();
            assert!((mob.health - 5.0).abs() < 1e-4);
        }
        let mut rng = Rng::new(3);
        assert!(!crate::items::mob_loot(MobKind::IronGolem, &mut rng).is_empty());
        assert!(crate::items::mob_loot(MobKind::Horse, &mut rng).is_empty());
        assert!(crate::items::mob_loot(MobKind::Wolf, &mut rng).is_empty());
    }

    #[test]
    fn tamed_wolf_and_iron_golem_guard_against_hostiles() {
        // tamed wolf bites a zombie next to it
        let (mut world, gy) = flat_arena();
        world.time = 0.75 * crate::world::DAY_LENGTH;
        let mut wolf = Mob::new(MobKind::Wolf, Vec3::new(6.5, gy as f32 + 1.02, 6.5));
        wolf.tamed = true;
        let mut mobs = vec![wolf, Mob::new(MobKind::Zombie, Vec3::new(8.5, gy as f32 + 1.02, 6.5))];
        let mut player = Player::new(Vec3::new(12.5, gy as f32 + 1.02, 12.5));
        let mut rng = Rng::new(17);
        let mut arrows = Vec::new();
        for _ in 0..90 {
            let _ = update_mobs(&mut world, &mut mobs, &mut player, &mut arrows, 1.0 / 60.0, &mut rng);
        }
        let zombie = mobs.iter().find(|m| m.kind == MobKind::Zombie).expect("zombie still alive");
        assert!(zombie.health < 20.0, "tamed wolf should have bitten the zombie (hp {})", zombie.health);

        // iron golem punches a zombie near its village home
        let (mut world, gy) = flat_arena();
        world.time = 0.75 * crate::world::DAY_LENGTH;
        let mut golem = Mob::new(MobKind::IronGolem, Vec3::new(8.5, gy as f32 + 1.02, 12.5));
        golem.home = golem.pos;
        let mut mobs = vec![golem, Mob::new(MobKind::Zombie, Vec3::new(10.5, gy as f32 + 1.02, 12.5))];
        let mut player = Player::new(Vec3::new(20.5, gy as f32 + 1.02, 20.5));
        let mut rng = Rng::new(23);
        let mut arrows = Vec::new();
        for _ in 0..45 {
            let _ = update_mobs(&mut world, &mut mobs, &mut player, &mut arrows, 1.0 / 60.0, &mut rng);
        }
        let zombie = mobs.iter().find(|m| m.kind == MobKind::Zombie).expect("zombie still alive");
        assert!(
            zombie.health <= 14.5,
            "iron golem should have punched the zombie for 6 (hp {})",
            zombie.health
        );
    }

}

