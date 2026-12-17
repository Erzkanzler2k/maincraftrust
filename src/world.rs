// Voxel world: chunks, procedural generation, biome-specific features,
// landmarks, block edits, raycasting and save/load.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::Read;

use glam::{IVec3, Vec3};

use crate::block::*;
use crate::items::{ChestState, FurnaceState};
use crate::noise::{fbm2, fbm3, frand, hash2, hash3, perlin2, perlin3, Rng};

pub const CHUNK_SIZE: usize = 16;
pub const WORLD_HEIGHT: usize = 128;
pub const SEA_LEVEL: i32 = 60;
pub const DAY_LENGTH: f64 = 1200.0; // seconds for a full day/night cycle
pub const SAVE_FILE: &str = "world.mcr";

/// Number of save slots; slot 0 is the legacy `world.mcr`, the rest are `world_2.mcr`..`world_5.mcr`.
pub const SAVE_SLOTS: usize = 5;

pub fn slot_path(slot: usize) -> String {
    if slot == 0 {
        SAVE_FILE.to_string()
    } else {
        format!("world_{}.mcr", slot + 1)
    }
}

/// Lightweight metadata for the worlds menu (header parse, works for MCR1..MCR11 files).
#[derive(Clone, Debug)]
pub struct SaveMeta {
    pub seed: u32,
    pub time: f64,
    pub pos: Vec3,
    pub health: f32,
    pub dimension: Dimension,
    pub size: u64,
    pub modified: Option<std::time::SystemTime>,
}

pub fn peek_save(path: &str) -> Option<SaveMeta> {
    let md = fs::metadata(path).ok()?;
    let data = fs::read(path).ok()?;
    let mut r = Cursor { data: &data, pos: 0 };
    let magic = r.take(4)?;
    let has_dim = match magic {
        b"MCR1" | b"MCR2" | b"MCR3" | b"MCR4" | b"MCR5" => false,
        b"MCR6" | b"MCR7" | b"MCR8" | b"MCR9" | b"MCRA" | b"MCRB" => true,
        _ => return None,
    };
    let dimension = if has_dim { Dimension::from_index(r.u8()?) } else { Dimension::Overworld };
    let seed = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
    let time = f64::from_le_bytes(r.take(8)?.try_into().ok()?);
    for _ in 0..3 {
        r.f32()?;
    }
    let edit_count = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
    let skip = (edit_count as usize).checked_mul(11)?;
    if r.pos.checked_add(skip)? > data.len() {
        return None;
    }
    r.pos += skip;
    let pos = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
    let _yaw = r.f32()?;
    let _pitch = r.f32()?;
    let health = r.f32()?;
    if !pos.is_finite() || !health.is_finite() {
        return None;
    }
    Some(SaveMeta {
        seed,
        time,
        pos,
        health,
        dimension,
        size: md.len(),
        modified: md.modified().ok(),
    })
}
pub const REGION: i32 = 160; // landmark placement region size
pub const SWAMP_HUT_CELL: i32 = 80;
pub const MANSION_CELL: i32 = 256;
pub const RUIN_CELL: i32 = 64;
pub const GEODE_CELL: i32 = 48;
pub const SHAFT_CELL: i32 = 96;
pub const LAVA_FALL_CELL: i32 = 40;
pub const MONUMENT_CELL: i32 = 448;
pub const BRIDGE_CELL: i32 = 96;
pub const ROCK_ARCH_CELL: i32 = 160;
pub const RUINED_PORTAL_CELL: i32 = 224;
pub const CATACOMB_CELL: i32 = 128;
pub const WATER_VILLAGE_CELL: i32 = 208;
pub const SUNKEN_CITY_CELL: i32 = 320;
pub const CHERRY_SHRINE_CELL: i32 = 256;
pub const AUTUMN_CABIN_CELL: i32 = 256;
pub const MUSHROOM_HUT_CELL: i32 = 224;
pub const BANDIT_CAMP_CELL: i32 = 192;
pub const CRYSTAL_SHRINE_CELL: i32 = 256;
pub const GLACIER_CHAPEL_CELL: i32 = 256;
pub const MOOR_STONES_CELL: i32 = 192;
pub const BIRCH_LODGE_CELL: i32 = 224;
pub const WINDMILL_CELL: i32 = 256;
pub const LIGHTHOUSE_CELL: i32 = 320;
pub const OASIS_CELL: i32 = 224;
pub const PIER_CELL: i32 = 192;
pub const CRYPT_CELL: i32 = 288;
pub const ARENA_CELL: i32 = 320;
pub const FORGE_CELL: i32 = 256;
pub const CAMP_CELL: i32 = 224;
pub const RUINS_CELL: i32 = 160;
pub const COLOSSEUM_CELL: i32 = 384;
pub const VAULT_CELL: i32 = 192;
pub const DEEP_FORGE_CELL: i32 = 208;
pub const TRADEPOST_CELL: i32 = 320;
pub const HERMIT_CELL: i32 = 256;

/// Village houses: (offset x, offset z, width, depth, door side: 0 = -X wall, 1 = +X wall, 3 = +Z wall)
pub const VILLAGE_HOUSES: [(i32, i32, i32, i32, u8); 5] = [
    (5, -15, 7, 5, 0),
    (-13, -14, 5, 5, 1),
    (-14, 6, 7, 5, 1),
    (5, 7, 5, 5, 0),
    (12, -7, 5, 5, 3),
];
pub const DUNGEON_CELL: i32 = 112; // dungeon candidate grid
pub const MINESHAFT_CELL: i32 = 64; // mineshaft hub grid

#[inline]
pub fn chunk_idx(x: usize, y: usize, z: usize) -> usize {
    (y * CHUNK_SIZE + z) * CHUNK_SIZE + x
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Biome {
    Ocean,
    Beach,
    Plains,
    Forest,
    CherryGrove,
    Jungle,
    Savanna,
    Desert,
    Badlands,
    Snowy,
    Taiga,
    Mountains,
    Swamp,
    DarkForest,
    BambooJungle,
    MushroomFields,
    FrozenOcean,
    FlowerMeadow,
    AutumnForest,
    Glacier,
    CrystalFields,
    Moor,
    BirchGrove,
    VolcanicWastes,
    GoldenSteppe,
}

impl Biome {
    pub fn name(self) -> &'static str {
        match self {
            Biome::Ocean => "Ocean",
            Biome::Beach => "Beach",
            Biome::Plains => "Plains",
            Biome::Forest => "Forest",
            Biome::CherryGrove => "Cherry Grove",
            Biome::Jungle => "Jungle",
            Biome::Savanna => "Savanna",
            Biome::Desert => "Desert",
            Biome::Badlands => "Badlands",
            Biome::Snowy => "Snowy Plains",
            Biome::Taiga => "Taiga",
            Biome::Mountains => "Mountains",
            Biome::Swamp => "Swamp",
            Biome::DarkForest => "Dark Forest",
            Biome::BambooJungle => "Bamboo Jungle",
            Biome::MushroomFields => "Mushroom Fields",
            Biome::FrozenOcean => "Frozen Ocean",
            Biome::FlowerMeadow => "Flower Meadow",
            Biome::AutumnForest => "Autumn Forest",
            Biome::Glacier => "Glacier",
            Biome::CrystalFields => "Crystal Fields",
            Biome::Moor => "Moor",
            Biome::BirchGrove => "Birch Grove",
            Biome::VolcanicWastes => "Volcanic Wastes",
            Biome::GoldenSteppe => "Golden Steppe",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OceanFeature {
    None,
    Reef,
    Trench,
}

#[derive(Clone, Copy)]
pub struct ColumnInfo {
    pub height: i32,
    pub biome: Biome,
    pub temp: f32,
    /// 0 outside the badlands, 1 deep inside; drives height blending and surface dithering
    pub blend: f32,
    /// 0..1 canyon carving strength at this column (stepped walls + layered rock strata)
    pub canyon: f32,
    /// 0..1 terraced plateau uplift strength
    pub plateau: f32,
    /// ocean special feature (shallow reef shelf, deep trench)
    pub ocean: OceanFeature,
    /// true for land islands raised inside the open ocean (archipelagos)
    pub island: bool,
    /// 0..1 narrow deep ravine (fissure) carving strength at this column
    pub ravine: f32,
}

#[derive(Clone, Copy)]
pub struct RayHit {
    pub block: IVec3,
    pub normal: IVec3,
    pub id: u8,
    pub dist: f32,
}

pub struct Chunk {
    pub blocks: Vec<u8>,
    pub dirty: bool,
}

impl Chunk {
    pub fn new() -> Self {
        Self {
            blocks: vec![AIR; CHUNK_SIZE * CHUNK_SIZE * WORLD_HEIGHT],
            dirty: true,
        }
    }
}

#[inline]
fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Layered terracotta colours for the badlands. Band offset drifts with a soft 2D noise
/// so the strata undulate instead of forming straight stripes.
fn badlands_block(y: i32, wx: i32, wz: i32, seed: u32) -> u8 {
    const PALETTE: [u8; 11] = [
        TERRA_ORANGE, TERRA_RED, TERRA_WHITE, TERRA_YELLOW, TERRA_ORANGE, TERRA_BROWN,
        TERRA_WHITE, TERRA_RED, TERRA_YELLOW, TERRA_ORANGE, TERRA_BROWN,
    ];
    let wobble = (perlin2(wx as f32 * 0.05, wz as f32 * 0.05, seed.wrapping_add(707)) * 2.5).round() as i32
        + (perlin2(wx as f32 * 0.019, wz as f32 * 0.019, seed.wrapping_add(708)) * 4.0).round() as i32;
    let k = y.div_euclid(2) + wobble + 900;
    PALETTE[k.rem_euclid(PALETTE.len() as i32) as usize]
}

/// Layered rock strata used for canyon walls and floors: banded stone, sandstone,
/// gravel and occasional terracotta seams.
fn canyon_block(y: i32, wx: i32, wz: i32, seed: u32) -> u8 {
    const PALETTE: [u8; 8] = [STONE, STONE, SANDSTONE, GRAVEL, STONE, TERRA_ORANGE, STONE, TERRA_RED];
    let wobble = (perlin2(wx as f32 * 0.04, wz as f32 * 0.04, seed.wrapping_add(5310)) * 2.0).round() as i32;
    let k = y.div_euclid(3) + wobble + 1000;
    PALETTE[k.rem_euclid(PALETTE.len() as i32) as usize]
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Dimension {
    Overworld,
    Nether,
    End,
    Aether,
}

impl Dimension {
    pub fn index(self) -> u8 {
        match self {
            Dimension::Overworld => 0,
            Dimension::Nether => 1,
            Dimension::End => 2,
            Dimension::Aether => 3,
        }
    }
    pub fn from_index(v: u8) -> Dimension {
        match v {
            1 => Dimension::Nether,
            2 => Dimension::End,
            3 => Dimension::Aether,
            _ => Dimension::Overworld,
        }
    }
}

/// Cardinal/directional offsets used by pistons and sources: +X, -X, +Y, -Y, +Z, -Z.
pub const DIRS6: [(i32, i32, i32); 6] = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];
/// Horizontal repeater facings: +X, -X, +Z, -Z.
pub const HORIZ_FACING: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Weather {
    Clear,
    Rain,
    Thunder,
    Fog,
    Blizzard,
    Hail,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Season {
    Spring,
    Summer,
    Autumn,
    Winter,
}

/// Days per season; four seasons make a 16-day year (one day = DAY_LENGTH seconds).
pub const SEASON_DAYS: u32 = 4;
pub const SEASON_NAMES: [&str; 4] = ["SPRING", "SUMMER", "AUTUMN", "WINTER"];

impl Season {
    pub fn index(self) -> u8 {
        match self {
            Season::Spring => 0,
            Season::Summer => 1,
            Season::Autumn => 2,
            Season::Winter => 3,
        }
    }
    pub fn from_index(i: u8) -> Season {
        match i % 4 {
            0 => Season::Spring,
            1 => Season::Summer,
            2 => Season::Autumn,
            _ => Season::Winter,
        }
    }
    pub fn name(self) -> &'static str {
        SEASON_NAMES[self.index() as usize]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Precip {
    None,
    Rain,
    Snow,
}

pub const WEATHER_PERIOD: f64 = 300.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PistonState {
    /// direction index into DIRS6
    pub dir: u8,
    pub extended: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ObserverState {
    /// direction the observer faces (detected side); output goes to the opposite cell
    pub dir: u8,
    /// remaining pulse time in seconds (active while > 0)
    pub pulse: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct RepeaterState {
    /// horizontal facing index into HORIZ_FACING
    pub facing: u8,
    /// delay in redstone ticks (1..=4, each 0.2 s)
    pub delay: u8,
    pub output: bool,
    pub pending: Option<bool>,
    pub timer: f32,
}

pub const WATER_TICK: f32 = 0.2;
pub const LAVA_TICK: f32 = 0.6;

/// Shared village store used by the autonomous villager simulation: gathered resources,
/// food, tools/raw materials. Defaults are seeded on first use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VillageStock {
    pub wood: u32,
    pub planks: u32,
    pub cobble: u32,
    pub coal: u32,
    pub iron_ore: u32,
    pub iron: u32,
    pub food: u32,
    pub wool: u32,
    pub herbs: u32,
}

impl VillageStock {
    pub fn initial() -> Self {
        Self { wood: 2, planks: 16, cobble: 8, coal: 2, iron_ore: 1, iron: 0, food: 8, wool: 0, herbs: 0 }
    }
}

pub struct World {
    pub seed: u32,
    pub dimension: Dimension,
    pub chunks: HashMap<(i32, i32), Chunk>,
    pub edits: HashMap<(i32, i32), HashMap<u16, u8>>,
    pub time: f64,
    pub spawn: Vec3,
    /// active fluid cells waiting for the next water tick
    pub water_pending: VecDeque<(i32, i32, i32)>,
    pub water_queued: HashSet<(i32, i32, i32)>,
    pub water_timer: f32,
    /// active lava cells waiting for the next (slower) lava tick
    pub lava_pending: VecDeque<(i32, i32, i32)>,
    pub lava_queued: HashSet<(i32, i32, i32)>,
    pub lava_timer: f32,
    /// positions quenched by water since the last tick (obsidian / cobblestone formed)
    pub lava_events: Vec<(i32, i32, i32)>,
    /// positions of redstone components (dust, torches, levers, lamps, doors)
    pub redstone_cells: HashSet<(i32, i32, i32)>,
    /// levers currently switched on
    pub levers_on: HashSet<(i32, i32, i32)>,
    /// computed power level of dust cells (0..15), derived by resolve_redstone()
    pub dust_power: HashMap<(i32, i32, i32), u8>,
    pub redstone_dirty: bool,
    /// active fire blocks and their remaining life (seconds), advanced by tick_fire
    pub fire_cells: HashSet<(i32, i32, i32)>,
    pub fire_life: HashMap<(i32, i32, i32), f32>,
    pub fire_timer: f32,
    fire_tick_count: u64,
    /// optional weather override for tests/debug (None = derived from seed + time)
    pub weather_forced: Option<Weather>,
    /// planted crop growth timers: position -> seconds accumulated toward the next stage
    pub crop_growth: HashMap<(i32, i32, i32), f32>,
    /// conveyor belt facing (HORIZ_FACING index) keyed by base position
    pub conveyors: HashMap<(i32, i32, i32), u8>,
    /// logic gate facing (NOT/AND/OR) keyed by position
    pub gates: HashMap<(i32, i32, i32), u8>,
    /// toggle flip-flop state: facing, output, last back input
    pub toggles: HashMap<(i32, i32, i32), (u8, bool, bool)>,
    /// surface water cells frozen by winter weather (thawed back to water in spring/summer)
    pub frozen_ice: HashSet<(i32, i32, i32)>,
    /// village reputation keyed by region cell (rx, rz); higher = discounts, low = refusal
    pub reputation: HashMap<(i32, i32), i32>,
    /// persisted villager trade states: (rx, rz, villager index, offer index) -> (uses, demand)
    pub trade_states: HashMap<(i32, i32, u8, u8), (u8, u8)>,
    /// observers: facing direction and remaining pulse timer
    pub observers: HashMap<(i32, i32, i32), ObserverState>,
    /// armed TNT fuses (seconds remaining)
    pub tnt_fuses: HashMap<(i32, i32, i32), f32>,
    /// piston facing + extended state, keyed by base position
    pub pistons: HashMap<(i32, i32, i32), PistonState>,
    /// repeaters: facing, delay, output and pending delay timer
    pub repeaters: HashMap<(i32, i32, i32), RepeaterState>,
    /// placed furnaces and their smelting state, keyed by block position
    pub furnaces: HashMap<(i32, i32, i32), FurnaceState>,
    /// opened chests (generated village chests are materialised on first open and stored here)
    pub chests: HashMap<(i32, i32, i32), ChestState>,
    /// autonomous village simulation state (MCR11 trailing section)
    pub village_stock: HashMap<(i32, i32), VillageStock>,
    pub village_extra: HashMap<(i32, i32), u32>,
    pub village_built: HashMap<(i32, i32), u32>,
    /// pending house blocks per village, stored in reverse build order (pop = next block)
    pub village_blueprints: HashMap<(i32, i32), Vec<(i32, i32, i32, u8)>>,
    /// transient birth cooldown per village
    pub village_birth_cd: HashMap<(i32, i32), f32>,
    /// true after the Ender Dragon has been defeated in this session
    pub end_dragon_defeated: bool,
    /// unlocked achievement indices (see crate::achievements::LIST)
    pub achievements: HashSet<u32>,
    /// active village contract and number of completed contracts
    pub active_quest: Option<crate::quests::ActiveQuest>,
    pub quests_completed: u32,
}

impl World {
    pub fn new(seed: u32) -> Self {
        Self::new_with_dimension(seed, Dimension::Overworld)
    }

    pub fn new_with_dimension(seed: u32, dimension: Dimension) -> Self {
        Self {
            seed,
            dimension,
            chunks: HashMap::new(),
            edits: HashMap::new(),
            time: 0.22 * DAY_LENGTH,
            spawn: Vec3::new(8.5, 80.0, 8.5),
            water_pending: VecDeque::new(),
            water_queued: HashSet::new(),
            water_timer: 0.0,
            lava_pending: VecDeque::new(),
            lava_queued: HashSet::new(),
            lava_timer: 0.0,
            lava_events: Vec::new(),
            redstone_cells: HashSet::new(),
            levers_on: HashSet::new(),
            dust_power: HashMap::new(),
            redstone_dirty: false,
            fire_cells: HashSet::new(),
            fire_life: HashMap::new(),
            fire_timer: 0.0,
            fire_tick_count: 0,
            weather_forced: None,
            crop_growth: HashMap::new(),
            conveyors: HashMap::new(),
            gates: HashMap::new(),
            toggles: HashMap::new(),
            frozen_ice: HashSet::new(),
            reputation: HashMap::new(),
            trade_states: HashMap::new(),
            observers: HashMap::new(),
            tnt_fuses: HashMap::new(),
            pistons: HashMap::new(),
            repeaters: HashMap::new(),
            furnaces: HashMap::new(),
            chests: HashMap::new(),
            village_stock: HashMap::new(),
            village_extra: HashMap::new(),
            village_built: HashMap::new(),
            village_blueprints: HashMap::new(),
            village_birth_cd: HashMap::new(),
            end_dragon_defeated: false,
            achievements: HashSet::new(),
            active_quest: None,
            quests_completed: 0,
        }
    }

    /// Unlock an achievement by key; returns true only the first time.
    pub fn unlock_achievement(&mut self, key: &str) -> bool {
        if let Some(i) = crate::achievements::index_of(key) {
            self.achievements.insert(i as u32)
        } else {
            false
        }
    }

    pub fn has_achievement(&self, key: &str) -> bool {
        crate::achievements::index_of(key).map_or(false, |i| self.achievements.contains(&(i as u32)))
    }

    /// Shared village store; creates the initial stock on first access.
    pub fn village_stock_mut(&mut self, key: (i32, i32)) -> &mut VillageStock {
        self.village_stock.entry(key).or_insert_with(VillageStock::initial)
    }

    /// Advance all furnaces by dt seconds. Returns positions of furnaces that finished smelting.
    pub fn tick_furnaces(&mut self, dt: f32) -> Vec<(i32, i32, i32)> {
        let mut done = Vec::new();
        for (&pos, f) in self.furnaces.iter_mut() {
            if f.tick(dt) {
                done.push(pos);
            }
        }
        done
    }

    /// Unclamped terrain height before biome-specific shaping (used for coast checks).
    fn base_height(&self, x: i32, z: i32) -> f32 {
        let s = self.seed;
        let fx = x as f32;
        let fz = z as f32;
        let cont = fbm2(fx * 0.0022, fz * 0.0022, 3, s);
        let hills = fbm2(fx * 0.011, fz * 0.011, 4, s.wrapping_add(11));
        let mask = smoothstep(0.08, 0.5, cont);
        let ridge_n = perlin2(fx * 0.008, fz * 0.008, s.wrapping_add(23));
        let ridge = (1.0 - ridge_n.abs()).clamp(0.0, 1.0);
        // gentle rolling bumps everywhere so even lowlands are never a flat carpet
        let rolling = perlin2(fx * 0.024, fz * 0.024, s.wrapping_add(31)) * 3.5;
        64.0 + cont * 22.0 + hills * (5.5 + 11.0 * mask) + rolling + mask * ridge * 30.0
    }

    /// True if any column within ~18 blocks has terrain below sea level.
    fn near_water(&self, x: i32, z: i32) -> bool {
        for (dx, dz) in [(18, 0), (-18, 0), (0, 18), (0, -18), (13, 13), (-13, 13), (13, -13), (-13, -13)] {
            if self.base_height(x + dx, z + dz) < SEA_LEVEL as f32 {
                return true;
            }
        }
        false
    }

    /// River corridor influence 0..1: 1 in the deepest part of the channel, 0 away from rivers.
    /// Uses the same domain warp as column_info so channel edges match terrain shaping.
    pub fn river_strength(&self, x: i32, z: i32) -> f32 {
        let s = self.seed;
        let fx = x as f32;
        let fz = z as f32;
        let wfx = fx + perlin2(fx * 0.013, fz * 0.013, s.wrapping_add(555)) * 28.0
            + perlin2(fx * 0.047, fz * 0.047, s.wrapping_add(556)) * 7.0;
        let wfz = fz + perlin2(fx * 0.013, fz * 0.013, s.wrapping_add(557)) * 28.0
            + perlin2(fx * 0.047, fz * 0.047, s.wrapping_add(558)) * 7.0;
        let n = fbm2(wfx * 0.0021, wfz * 0.0021, 2, s.wrapping_add(4101))
            + perlin2(fx * 0.011, fz * 0.011, s.wrapping_add(4102)) * 0.012;
        let w = 0.030f32;
        let d = n.abs();
        if d >= w {
            0.0
        } else {
            let t = 1.0 - d / w;
            t * t * (3.0 - 2.0 * t)
        }
    }

    /// Canyon corridor influence 0..1: winding dry canyons carved into inland terrain with
    /// stepped terraces and layered rock walls.
    pub fn canyon_strength(&self, x: i32, z: i32) -> f32 {
        let s = self.seed;
        let fx = x as f32;
        let fz = z as f32;
        let wfx = fx + perlin2(fx * 0.009, fz * 0.009, s.wrapping_add(5200)) * 34.0
            + perlin2(fx * 0.031, fz * 0.031, s.wrapping_add(5201)) * 9.0;
        let wfz = fz + perlin2(fx * 0.009, fz * 0.009, s.wrapping_add(5202)) * 34.0
            + perlin2(fx * 0.031, fz * 0.031, s.wrapping_add(5203)) * 9.0;
        let n = fbm2(wfx * 0.00135, wfz * 0.00135, 2, s.wrapping_add(5210))
            + perlin2(fx * 0.008, fz * 0.008, s.wrapping_add(5211)) * 0.012;
        let w = 0.040f32;
        let d = n.abs();
        if d >= w {
            0.0
        } else {
            let t = 1.0 - d / w;
            t * t * (3.0 - 2.0 * t)
        }
    }

    /// Ravine corridor influence 0..1: narrow, very deep fissures cut into dry terrain.
    pub fn ravine_strength(&self, x: i32, z: i32) -> f32 {
        let s = self.seed;
        let fx = x as f32;
        let fz = z as f32;
        let wfx = fx + perlin2(fx * 0.011, fz * 0.011, s.wrapping_add(5300)) * 30.0
            + perlin2(fx * 0.037, fz * 0.037, s.wrapping_add(5301)) * 8.0;
        let wfz = fz + perlin2(fx * 0.011, fz * 0.011, s.wrapping_add(5302)) * 30.0
            + perlin2(fx * 0.037, fz * 0.037, s.wrapping_add(5303)) * 8.0;
        let n = fbm2(wfx * 0.0016, wfz * 0.0016, 2, s.wrapping_add(5310))
            + perlin2(fx * 0.009, fz * 0.009, s.wrapping_add(5311)) * 0.010;
        let w = 0.016f32;
        let d = n.abs();
        if d >= w {
            0.0
        } else {
            let t = 1.0 - d / w;
            t * t * (3.0 - 2.0 * t)
        }
    }

    /// True where a natural rock bridge layer spans a ravine.
    pub fn ravine_bridge_at(&self, x: i32, z: i32) -> bool {
        self.ravine_strength(x, z) > 0.35
            && perlin2(x as f32 * 0.02, z as f32 * 0.02, self.seed.wrapping_add(5410)) > 0.42
    }

    /// Underground lava tube network: winding 3D tube cells (with lava pooled at the bottom).
    pub fn lava_tube_at(&self, x: i32, y: i32, z: i32) -> bool {
        if !(6..=38).contains(&y) {
            return false;
        }
        let n = perlin3(x as f32 * 0.032, y as f32 * 0.085, z as f32 * 0.032, self.seed.wrapping_add(7100));
        n.abs() < 0.055
    }

    /// Underground cave biome zone: 0 ordinary, 1 crystal caves (amethyst), 2 mushroom grotto.
    pub fn cave_biome_at(&self, x: i32, y: i32, z: i32) -> u8 {
        if !(6..=44).contains(&y) {
            return 0;
        }
        let n = perlin2(x as f32 * 0.0065, z as f32 * 0.0065, self.seed.wrapping_add(7200))
            + perlin2(x as f32 * 0.019, z as f32 * 0.019, self.seed.wrapping_add(7201)) * 0.25;
        if n > 0.34 {
            1
        } else if n < -0.34 {
            2
        } else {
            0
        }
    }

    /// Underground river corridor influence 0..1 (channels carved below safe crust).
    pub fn underground_river_strength(&self, x: i32, z: i32) -> f32 {
        let s = self.seed;
        let fx = x as f32;
        let fz = z as f32;
        let wfx = fx + perlin2(fx * 0.012, fz * 0.012, s.wrapping_add(7420)) * 26.0;
        let wfz = fz + perlin2(fx * 0.012, fz * 0.012, s.wrapping_add(7421)) * 26.0;
        let n = fbm2(wfx * 0.0018, wfz * 0.0018, 2, s.wrapping_add(7430))
            + perlin2(fx * 0.01, fz * 0.01, s.wrapping_add(7431)) * 0.010;
        let w = 0.032f32;
        let d = n.abs();
        if d >= w {
            0.0
        } else {
            let t = 1.0 - d / w;
            t * t * (3.0 - 2.0 * t)
        }
    }

    pub fn column_info(&self, x: i32, z: i32) -> ColumnInfo {
        let s = self.seed;
        let fx = x as f32;
        let fz = z as f32;
        let cont = fbm2(fx * 0.0022, fz * 0.0022, 3, s);
        let mask = smoothstep(0.08, 0.5, cont);
        let base_raw = self.base_height(x, z);
        // high mountain ranges: ridged uplift inland so peaks rise above the snow line
        let range = perlin2(fx * 0.0045, fz * 0.0045, s.wrapping_add(6100));
        let peak = (1.0 - perlin2(fx * 0.0072, fz * 0.0072, s.wrapping_add(6101)).abs()).clamp(0.0, 1.0);
        let uplift = smoothstep(-0.05, 0.35, cont) * smoothstep(0.05, 0.45, range) * (5.0 + 30.0 * peak * peak);
        let raw = base_raw + uplift;
        // domain warp makes biome borders ragged and natural instead of smooth contours
        let wfx = fx + perlin2(fx * 0.013, fz * 0.013, s.wrapping_add(555)) * 28.0
            + perlin2(fx * 0.047, fz * 0.047, s.wrapping_add(556)) * 7.0;
        let wfz = fz + perlin2(fx * 0.013, fz * 0.013, s.wrapping_add(557)) * 28.0
            + perlin2(fx * 0.047, fz * 0.047, s.wrapping_add(558)) * 7.0;
        let mut temp = fbm2(wfx * 0.0014, wfz * 0.0014, 2, s.wrapping_add(101))
            + fbm2(wfx * 0.008, wfz * 0.008, 2, s.wrapping_add(151)) * 0.025;
        let humid = fbm2(wfx * 0.0017, wfz * 0.0017, 2, s.wrapping_add(202))
            + fbm2(wfx * 0.009, wfz * 0.009, 2, s.wrapping_add(252)) * 0.025;
        let weird = fbm2(wfx * 0.0031, wfz * 0.0031, 2, s.wrapping_add(303));
        temp -= ((raw - 70.0) * 0.006).max(-0.22).min(0.22);
        // ragged small-scale climate jitter so biome borders interlock instead of a clean cut
        let border = perlin2(fx * 0.09, fz * 0.09, s.wrapping_add(950)) * 0.018
            + perlin2(fx * 0.27, fz * 0.27, s.wrapping_add(951)) * 0.009;
        let temp_b = temp + border;
        let humid_b = humid - border * 0.8;

        // 0 at the badlands climate boundary, 1 well inside
        let bad_w = smoothstep(0.16, 0.36, temp_b) * (1.0 - smoothstep(-0.30, -0.10, humid_b));
        // low-frequency selectors for the extra biomes
        let birch_n = perlin2(wfx * 0.006, wfz * 0.006, s.wrapping_add(3222));
        let moor_n = perlin2(wfx * 0.0048, wfz * 0.0048, s.wrapping_add(3111))
            + perlin2(wfx * 0.017, wfz * 0.017, s.wrapping_add(3112)) * 0.25;
        let volcano_n = perlin2(wfx * 0.0042, wfz * 0.0042, s.wrapping_add(3300))
            + perlin2(wfx * 0.016, wfz * 0.016, s.wrapping_add(3301)) * 0.22;
        let steppe_n = perlin2(wfx * 0.0052, wfz * 0.0052, s.wrapping_add(3350))
            + perlin2(wfx * 0.019, wfz * 0.019, s.wrapping_add(3351)) * 0.2;

        let mut biome = if cont < -0.27 {
            if temp_b < -0.30 { Biome::FrozenOcean } else { Biome::Ocean }
        } else if volcano_n > 0.26 && temp_b > 0.13 && temp_b < 0.34 && humid_b > -0.08 && humid_b < 0.12 {
            Biome::VolcanicWastes
        } else if temp_b > 0.2 {
            if humid_b < -0.12 {
                Biome::Badlands
            } else if humid_b < 0.07 {
                Biome::Desert
            } else {
                Biome::Savanna
            }
        } else if temp_b > 0.09 && humid_b < 0.12 {
            // warm dry belt around badlands/deserts: dry savanna and sand, never lush green
            if humid_b < 0.02 { Biome::Desert } else { Biome::Savanna }
        } else if temp_b < -0.2 {
            if temp_b < -0.30 && humid_b > 0.0 {
                Biome::Glacier
            } else if humid_b > 0.08 {
                Biome::Taiga
            } else {
                Biome::Snowy
            }
        } else if weird > 0.20 && weird <= 0.36 && temp_b > -0.08 && temp_b < 0.14 && humid_b > 0.0 && humid_b < 0.10 {
            Biome::CrystalFields
        } else if weird > 0.36 && temp_b > -0.05 && temp_b < 0.30 && humid_b > 0.0 {
            Biome::MushroomFields
        } else if weird > 0.04 && temp_b > 0.0 && temp_b < 0.18 && humid_b > 0.03 && humid_b < 0.16 {
            Biome::FlowerMeadow
        } else if steppe_n > 0.16 && temp_b > -0.02 && temp_b < 0.15 && humid_b > 0.0 && humid_b < 0.18 {
            Biome::GoldenSteppe
        } else if temp_b > 0.04 && humid_b > 0.22 {
            if weird > 0.10 { Biome::BambooJungle } else { Biome::Jungle }
        } else if humid_b > 0.20 && (-0.08..=0.20).contains(&temp_b) && weird < -0.03 {
            Biome::Swamp
        } else if humid_b > 0.07 {
            if humid_b > 0.16 && temp_b > 0.0 && temp_b < 0.18 && weird > 0.12 {
                Biome::AutumnForest
            } else if (-0.12..=0.13).contains(&temp_b) && weird > 0.02 {
                Biome::CherryGrove
            } else if humid_b > 0.10 && temp_b <= 0.04 && weird < -0.03 {
                Biome::DarkForest
            } else if birch_n > 0.20 && temp_b > -0.10 && temp_b < 0.14 && humid_b < 0.18 {
                Biome::BirchGrove
            } else {
                Biome::Forest
            }
        } else if temp_b > -0.05 && temp_b < 0.12 && moor_n > 0.18 {
            Biome::Moor
        } else {
            Biome::Plains
        };

        // terraced plateaus: flat mesa-like uplifts in dry/open biomes
        let pl_n = perlin2(fx * 0.0055, fz * 0.0055, s.wrapping_add(6200))
            + perlin2(fx * 0.018, fz * 0.018, s.wrapping_add(6201)) * 0.22
            + perlin2(fx * 0.047, fz * 0.047, s.wrapping_add(6202)) * 0.11;
        let plateau = if matches!(biome, Biome::Savanna | Biome::Desert | Biome::Badlands | Biome::Plains | Biome::Mountains) {
            smoothstep(0.28, 0.50, pl_n)
        } else {
            0.0
        };

        // mesa terraces blend smoothly into the surrounding terrain (no cliff at the border)
        let mut hf = raw;
        if biome == Biome::Badlands {
            let t = ((raw - 64.0) / 4.0).max(0.0);
            let q = t.floor();
            let f = t - q;
            let terraced = 64.0 + (q + smoothstep(0.4, 0.95, f)) * 4.0;
            let wobble = perlin2(fx * 0.07, fz * 0.07, s.wrapping_add(918)) * 1.1;
            hf = raw + ((terraced + wobble) - raw) * bad_w * 0.9;
        } else if biome == Biome::Swamp {
            // low, wet basin with shallow pools dipping below sea level
            hf = 61.5 + (raw - 64.0) * 0.22 + perlin2(fx * 0.045, fz * 0.045, s.wrapping_add(1281)) * 1.6;
        } else if biome == Biome::DarkForest {
            hf = raw + 1.5;
        } else if biome == Biome::BambooJungle {
            hf = raw + 0.5;
        } else if biome == Biome::Glacier {
            hf = raw + 1.8;
        } else if biome == Biome::BirchGrove {
            hf = raw + 0.8;
        } else if biome == Biome::Moor {
            // rolling open hills with soft bumps
            hf = raw + 2.0 + perlin2(fx * 0.015, fz * 0.015, s.wrapping_add(3130)) * 2.2;
        } else if biome == Biome::CrystalFields {
            hf = raw + 0.4;
        } else if biome == Biome::VolcanicWastes {
            hf = raw + 2.2 + perlin2(fx * 0.02, fz * 0.02, s.wrapping_add(3360)) * 2.0;
        } else if biome == Biome::GoldenSteppe {
            hf = raw + 1.0 + perlin2(fx * 0.014, fz * 0.014, s.wrapping_add(3370)) * 1.2;
        }
        if plateau > 0.0 && raw > SEA_LEVEL as f32 + 4.0 && raw < 88.0 {
            let t = ((raw - 60.0) / 3.0).max(0.0);
            let stepped = 60.0 + (t.floor() + smoothstep(0.35, 0.95, t.fract())) * 3.0;
            // keep a bit of the natural slope so terraces read as soft benches, not rings
            let softened = raw * 0.2 + stepped * 0.8;
            let lifted = softened + 6.5;
            hf += (lifted - hf) * plateau;
        }

        // canyons: winding dry gorges with stepped terraces
        let mut canyon = 0.0f32;
        if !matches!(biome, Biome::Ocean | Biome::FrozenOcean | Biome::Beach | Biome::Swamp) && raw > SEA_LEVEL as f32 + 10.0 {
            let cs = self.canyon_strength(x, z);
            if cs > 0.0 {
                canyon = cs;
                let depth = 18.0 + (perlin2(fx * 0.0075, fz * 0.0075, s.wrapping_add(5103)) * 0.5 + 0.5) * 16.0;
                let carved = (hf - depth * cs).max((SEA_LEVEL + 3) as f32);
                let q = carved / 3.0;
                let stepped = (q.floor() + smoothstep(0.4, 0.95, q.fract())) * 3.0;
                let wobble = perlin2(fx * 0.06, fz * 0.06, s.wrapping_add(5104)) * 1.6;
                let inner = carved + ((stepped + wobble) - carved) * 0.32;
                let edge = smoothstep(0.0, 0.38, cs);
                hf += (inner - hf) * edge;
            }
        }

        // ravines: narrow, very deep fissures with steep 2-block stepped walls
        let mut ravine = 0.0f32;
        if canyon <= 0.05
            && !matches!(biome, Biome::Ocean | Biome::FrozenOcean | Biome::Beach | Biome::Swamp)
            && raw > SEA_LEVEL as f32 + 8.0
        {
            let rs = self.ravine_strength(x, z);
            if rs > 0.0 {
                ravine = rs;
                let depth = 26.0 + (perlin2(fx * 0.006, fz * 0.006, s.wrapping_add(5312)) * 0.5 + 0.5) * 20.0;
                let carved = (hf - depth * rs).max(10.0);
                let wobble = perlin2(fx * 0.075, fz * 0.075, s.wrapping_add(5314)) * 1.2;
                let inner = carved + wobble;
                let edge = smoothstep(0.0, 0.34, rs);
                hf += (inner - hf) * edge;
            }
        }

        // ocean: archipelagos (islands in open ocean), trenches and shallow reef shelves
        let was_ocean = matches!(biome, Biome::Ocean | Biome::FrozenOcean);
        let frozen_ocean = biome == Biome::FrozenOcean;
        let mut ocean_feat = OceanFeature::None;
        let mut island = false;
        if was_ocean {
            let cluster = perlin2(fx * 0.0035, fz * 0.0035, s.wrapping_add(6300));
            let arch = fbm2(fx * 0.008, fz * 0.008, 2, s.wrapping_add(6301));
            // keep archipelagos offshore (open deep ocean), not hugging the mainland coast
            if cont < -0.34 && cluster > 0.22 {
                let isl = smoothstep(0.30, 0.48, arch);
                if isl > 0.0 {
                    let target = SEA_LEVEL as f32 + 2.0 + smoothstep(0.32, 0.58, arch) * 9.0
                        + perlin2(fx * 0.04, fz * 0.04, s.wrapping_add(6302)) * 1.5;
                    hf += (target - hf) * isl;
                }
            }
            if hf <= SEA_LEVEL as f32 + 0.4 {
                let tr = perlin2(fx * 0.005, fz * 0.005, s.wrapping_add(6320))
                    + perlin2(fx * 0.018, fz * 0.018, s.wrapping_add(6321)) * 0.25;
                let tw = smoothstep(0.30, 0.55, tr);
                if tw > 0.0 {
                    hf -= tw * 20.0;
                    if tw > 0.5 {
                        ocean_feat = OceanFeature::Trench;
                    }
                }
                let rf = fbm2(fx * 0.02, fz * 0.02, 2, s.wrapping_add(6330))
                    + perlin2(fx * 0.05, fz * 0.05, s.wrapping_add(6331)) * 0.2;
                let rw = smoothstep(0.22, 0.42, rf) * (1.0 - tw);
                if rw > 0.0 {
                    let shelf = SEA_LEVEL as f32 - 4.0 - smoothstep(0.1, 0.4, rf) * 1.5;
                    if shelf > hf {
                        hf += (shelf - hf) * rw;
                    }
                    if rw > 0.5 && ocean_feat != OceanFeature::Trench {
                        ocean_feat = OceanFeature::Reef;
                    }
                }
            }
        }

        // rivers: winding channels carved below sea level through low and mid land
        if !matches!(biome, Biome::Ocean | Biome::FrozenOcean | Biome::Beach | Biome::Badlands) && cont > -0.15 && raw < 82.0 {
            let rs = self.river_strength(x, z);
            if rs > 0.0 {
                let bed = SEA_LEVEL as f32 - 3.2 - perlin2(fx * 0.02, fz * 0.02, s.wrapping_add(4110)) * 1.2;
                if bed < hf {
                    hf += (bed - hf) * rs.min(1.0);
                }
            }
            // lakes: shallow basins in lowlands
            if raw < 74.0 {
                let lk = perlin2(wfx * 0.0042, wfz * 0.0042, s.wrapping_add(4201))
                    + perlin2(fx * 0.017, fz * 0.017, s.wrapping_add(4202)) * 0.22;
                let lake = smoothstep(0.46, 0.66, lk);
                if lake > 0.0 {
                    let bed = SEA_LEVEL as f32 - 2.4 - perlin2(fx * 0.03, fz * 0.03, s.wrapping_add(4203)) * 0.8;
                    if bed < hf {
                        hf += (bed - hf) * lake * 0.9;
                    }
                }
            }
        }

        // expressive coastlines: coves, spits and headlands near the shoreline
        if !was_ocean && !matches!(biome, Biome::Swamp | Biome::Ocean | Biome::FrozenOcean | Biome::Beach) {
            let near = 1.0 - smoothstep(0.0, 6.0, (hf - SEA_LEVEL as f32).abs());
            if near > 0.0 {
                // bias slightly inward so shorelines gain coves and spits without creating new dry land
                hf += near * (perlin2(fx * 0.032, fz * 0.032, s.wrapping_add(6401)) * 1.8 - 0.9);
            }
        }
        let height = (hf.round() as i32).clamp(4, WORLD_HEIGHT as i32 - 6);

        // coast, beach, islands and mountains are decided after the height is known
        if was_ocean {
            if height > SEA_LEVEL + 1 {
                island = true;
                biome = if temp_b > 0.2 {
                    if humid_b < -0.1 { Biome::Desert } else { Biome::Savanna }
                } else if temp_b > 0.09 && humid_b < 0.12 {
                    if humid_b < 0.02 { Biome::Desert } else { Biome::Savanna }
                } else if temp_b < -0.2 {
                    if humid_b > 0.05 { Biome::Taiga } else { Biome::Snowy }
                } else if temp_b > 0.04 && humid_b > 0.2 {
                    if weird > 0.1 { Biome::BambooJungle } else { Biome::Jungle }
                } else if humid_b > 0.1 {
                    if temp_b <= 0.04 && weird < -0.03 { Biome::DarkForest } else { Biome::Forest }
                } else {
                    Biome::Plains
                };
                if height <= SEA_LEVEL + 2 {
                    biome = Biome::Beach;
                    island = false;
                }
                ocean_feat = OceanFeature::None;
            } else if height >= SEA_LEVEL - 2 {
                biome = Biome::Beach;
                ocean_feat = OceanFeature::None;
            } else {
                biome = if frozen_ocean { Biome::FrozenOcean } else { Biome::Ocean };
            }
        } else if biome != Biome::Badlands && biome != Biome::Ocean && biome != Biome::FrozenOcean
            && cont < -0.2 && height <= SEA_LEVEL + 2 && self.near_water(x, z)
        {
            // sandy coast only where water is actually nearby (no inland sand flats)
            biome = Biome::Beach;
        }
        if height > 86 && mask > 0.35 && !matches!(biome, Biome::Ocean | Biome::FrozenOcean | Biome::Beach | Biome::Badlands) {
            biome = Biome::Mountains;
        }
        if biome != Biome::Ocean && biome != Biome::Beach {
            ocean_feat = OceanFeature::None;
        }
        let canyon = if biome != Biome::Ocean && biome != Biome::FrozenOcean && biome != Biome::Beach && height > SEA_LEVEL { canyon } else { 0.0 };
        let ravine = if biome != Biome::Ocean && biome != Biome::FrozenOcean && biome != Biome::Beach && height > 4 { ravine } else { 0.0 };
        ColumnInfo {
            height,
            biome,
            temp,
            blend: if biome == Biome::Badlands { bad_w } else { 0.0 },
            canyon,
            plateau,
            ocean: ocean_feat,
            island,
            ravine,
        }
    }

    pub fn ensure_chunk(&mut self, cx: i32, cz: i32) {
        if self.chunks.contains_key(&(cx, cz)) {
            return;
        }
        let chunk = self.generate_chunk(cx, cz);
        self.chunks.insert((cx, cz), chunk);
        if !self.redstone_cells.is_empty() {
            self.redstone_dirty = true;
        }
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            if let Some(n) = self.chunks.get_mut(&(cx + dx, cz + dz)) {
                n.dirty = true;
            }
        }
    }

    /// Generate a chunk on a standalone world (safe to call from worker threads).
    pub fn generate_chunk_standalone(seed: u32, cx: i32, cz: i32, edits: Option<&HashMap<u16, u8>>) -> Chunk {
        let w = World::new(seed);
        w.generate_chunk_with(cx, cz, edits)
    }

    fn generate_chunk(&self, cx: i32, cz: i32) -> Chunk {
        let edits = self.edits.get(&(cx, cz));
        self.generate_chunk_with(cx, cz, edits)
    }

    fn generate_chunk_with(&self, cx: i32, cz: i32, edits: Option<&HashMap<u16, u8>>) -> Chunk {
        if self.dimension == Dimension::Nether {
            return self.generate_nether_chunk(cx, cz, edits);
        }
        if self.dimension == Dimension::End {
            return self.generate_end_chunk(cx, cz, edits);
        }
        if self.dimension == Dimension::Aether {
            return self.generate_aether_chunk(cx, cz, edits);
        }
        let mut chunk = Chunk::new();
        let blocks = &mut chunk.blocks;
        let s = self.seed;
        let x0 = cx * CHUNK_SIZE as i32;
        let z0 = cz * CHUNK_SIZE as i32;
        let mut cols = [(0i32, Biome::Plains, 0.0f32); CHUNK_SIZE * CHUNK_SIZE];

        // ---- terrain columns ----
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let wx = x0 + lx as i32;
                let wz = z0 + lz as i32;
                let col = self.column_info(wx, wz);
                let surf_biome = col.biome;
                cols[lz * CHUNK_SIZE + lx] = (col.height, surf_biome, col.temp);
                let h = col.height.min(WORLD_HEIGHT as i32 - 1);
                let snowy = matches!(col.biome, Biome::Snowy | Biome::Taiga | Biome::FrozenOcean | Biome::Glacier);

                let (mut top_id, mut sub_id) = match surf_biome {
                    Biome::Beach | Biome::Desert => (SAND, if surf_biome == Biome::Desert { SANDSTONE } else { SAND }),
                    Biome::Badlands => (RED_SAND, TERRA_RED),
                    Biome::Savanna => (SAVANNA_GRASS, DIRT),
                    Biome::Swamp => (if hash3(wx, 0, wz, s.wrapping_add(1301)) % 3 == 0 { MUD } else { GRASS }, DIRT),
                    Biome::DarkForest => (PODZOL, DIRT),
                    Biome::BambooJungle => (GRASS, DIRT),
                    Biome::Taiga => (PODZOL, DIRT),
                    Biome::Snowy => (SNOW, DIRT),
                    Biome::Ocean | Biome::FrozenOcean => (if hash3(wx, 0, wz, s.wrapping_add(71)) % 3 == 0 { SAND } else { GRAVEL }, GRAVEL),
                    Biome::MushroomFields => (MYCELIUM, DIRT),
                    Biome::FlowerMeadow => (GRASS, DIRT),
                    Biome::AutumnForest => (PODZOL, DIRT),
                    Biome::Glacier => {
                        let icy = perlin2(wx as f32 * 0.03, wz as f32 * 0.03, s.wrapping_add(3240)) > 0.05;
                        (if icy { ICE } else { SNOW }, ICE)
                    }
                    Biome::CrystalFields => {
                        (if hash3(wx, 0, wz, s.wrapping_add(3250)) % 4 == 0 { GRAVEL } else { STONE }, STONE)
                    }
                    Biome::Moor => (GRASS, DIRT),
                    Biome::BirchGrove => (GRASS, DIRT),
                    Biome::VolcanicWastes => {
                        let h = hash3(wx, 0, wz, s.wrapping_add(3380)) % 6;
                        (if h == 0 { OBSIDIAN } else if h <= 2 { GRAVEL } else { STONE }, STONE)
                    }
                    Biome::GoldenSteppe => {
                        (if hash3(wx, 0, wz, s.wrapping_add(3390)) % 4 == 0 { SAVANNA_GRASS } else { GRASS }, DIRT)
                    }
                    Biome::Mountains => {
                        if col.height > 98 {
                            (SNOW, SNOW)
                        } else if col.height > 84 {
                            (STONE, STONE)
                        } else {
                            (GRASS, DIRT)
                        }
                    }
                    _ => (GRASS, DIRT),
                };
                // ocean special features: shallow sandy/gravel reef shelves and deep gravel trenches
                if col.ocean == OceanFeature::Reef && col.height <= SEA_LEVEL {
                    top_id = if hash3(wx, 0, wz, s.wrapping_add(6340)) % 4 == 0 { GRAVEL } else { SAND };
                    sub_id = SAND;
                } else if col.ocean == OceanFeature::Trench && col.height <= SEA_LEVEL {
                    top_id = GRAVEL;
                    sub_id = GRAVEL;
                }
                // river and lake beds: gravel/sand floors under inland water
                if col.height <= SEA_LEVEL && !matches!(surf_biome, Biome::Ocean | Biome::FrozenOcean | Biome::Beach | Biome::Swamp) {
                    let hsel = hash3(wx, 0, wz, s.wrapping_add(4301)) % 4;
                    top_id = if self.river_strength(wx, wz) > 0.35 {
                        if hsel == 0 { SAND } else { GRAVEL }
                    } else if hsel < 2 {
                        SAND
                    } else {
                        GRAVEL
                    };
                    sub_id = GRAVEL;
                }

                let canyon_col = (col.canyon > 0.25 && col.height > SEA_LEVEL) || col.ravine > 0.25;
                let strata_floor = (h - 44).max(3);
                for y in 0..=h {
                    let id = if y == 0 {
                        BEDROCK
                    } else if y <= 2 && hash3(wx, y, wz, s.wrapping_add(5)) % 5 < (3 - y as u32) {
                        BEDROCK
                    } else if surf_biome == Biome::Badlands && y >= 26 {
                        if y == h {
                            RED_SAND
                        } else {
                            badlands_block(y, wx, wz, s)
                        }
                    } else if canyon_col && y >= strata_floor {
                        if y == h && hash3(wx, y, wz, s.wrapping_add(5300)) % 7 == 0 {
                            GRAVEL
                        } else {
                            canyon_block(y, wx, wz, s)
                        }
                    } else if y == h {
                        top_id
                    } else if y >= h - 3 {
                        sub_id
                    } else {
                        STONE
                    };
                    blocks[chunk_idx(lx, y as usize, lz)] = id;
                }

                // caves (leave a crust near the surface so oceans don't leak)
                if col.height > SEA_LEVEL + 2 && col.biome != Biome::Ocean && col.biome != Biome::FrozenOcean {
                    let top_cave = (h - 4).min(WORLD_HEIGHT as i32 - 1);
                    let fx = wx as f32;
                    let fz = wz as f32;
                    let mut y = 4;
                    while y <= top_cave {
                        let fy = y as f32;
                        let n1 = fbm3(fx * 0.042, fy * 0.06, fz * 0.042, 2, s.wrapping_add(303));
                        let n2 = perlin3(fx * 0.018, fy * 0.032, fz * 0.018, s.wrapping_add(404));
                        // large caverns: broad 3D blobs that open into rooms 12-25 blocks across
                        let cav = perlin3(fx * 0.028, fy * 0.052, fz * 0.028, s.wrapping_add(505))
                            + perlin3(fx * 0.061, fy * 0.11, fz * 0.061, s.wrapping_add(506)) * 0.35;
                        // rare huge connected chambers: extra low-frequency 3D noise
                        let mega = perlin3(fx * 0.0085, fy * 0.021, fz * 0.0085, s.wrapping_add(606));
                        // winding worm tunnels connect caves; lava tubes add a hot network lower down
                        let worm = perlin3(fx * 0.031, fy * 0.06, fz * 0.031, s.wrapping_add(515)).abs() < 0.05;
                        let tube = self.lava_tube_at(wx, y, wz);
                        if n1 > 0.36 || n2 > 0.5 || cav > 0.52 || mega > 0.60 || worm || tube {
                            let i = chunk_idx(lx, y as usize, lz);
                            if blocks[i] != BEDROCK {
                                blocks[i] = AIR;
                            }
                        }
                        y += 1;
                    }
                }

                // lava: deep cave lakes below y=8 and rarer pockets up to y=26
                if col.height > SEA_LEVEL + 2 && col.biome != Biome::Ocean && col.biome != Biome::FrozenOcean {
                    let fx = wx as f32;
                    let fz = wz as f32;
                    for y in 4..=26i32 {
                        let i = chunk_idx(lx, y as usize, lz);
                        if blocks[i] != AIR {
                            continue;
                        }
                        let pocket = perlin3(fx * 0.09, y as f32 * 0.18, fz * 0.09, s.wrapping_add(777)) > 0.42;
                        if y <= 8 || pocket {
                            blocks[i] = LAVA;
                        } else if y <= 12 && self.lava_tube_at(wx, y, wz) {
                            blocks[i] = LAVA;
                        }
                    }
                }

                // ravine bottom lava stream and occasional natural rock bridge layer
                if col.ravine > 0.4 && h < 48 {
                    let lt = (h + 2).min(SEA_LEVEL - 1).min(WORLD_HEIGHT as i32 - 2);
                    for y in (h + 1)..=lt {
                        if y > 3 {
                            blocks[chunk_idx(lx, y as usize, lz)] = LAVA;
                        }
                    }
                }
                if col.ravine > 0.35 && self.ravine_bridge_at(wx, wz) {
                    for y in (h + 7)..=(h + 9).min(WORLD_HEIGHT as i32 - 2) {
                        blocks[chunk_idx(lx, y as usize, lz)] = canyon_block(y, wx, wz, s);
                    }
                }

                // underground river channel (with occasional waterfall column)
                let urs = if col.height > SEA_LEVEL + 14
                    && !matches!(col.biome, Biome::Ocean)
                    && col.canyon < 0.1
                    && col.ravine < 0.2
                {
                    self.underground_river_strength(wx, wz)
                } else {
                    0.0
                };
                if urs > 0.15 {
                    let core = smoothstep(0.15, 0.75, urs);
                    let half = (2.0 + core * 2.5).round() as i32;
                    let cy = 21i32;
                    let ylo = (cy - half).max(4);
                    let yhi = (cy + half).min(h - 5).min(WORLD_HEIGHT as i32 - 8);
                    if yhi > ylo + 2 {
                        for y in ylo..=yhi {
                            let i = chunk_idx(lx, y as usize, lz);
                            if blocks[i] == BEDROCK {
                                continue;
                            }
                            blocks[i] = if y <= ylo + 2 { WATER } else { AIR };
                        }
                        if core > 0.55 && perlin2(wx as f32 * 0.045, wz as f32 * 0.045, s.wrapping_add(7410)) > 0.5 {
                            let top = (h - 5).min(44);
                            for y in (yhi + 1)..=top {
                                if y > 3 && y < WORLD_HEIGHT as i32 - 1 {
                                    let i = chunk_idx(lx, y as usize, lz);
                                    if blocks[i] != BEDROCK {
                                        blocks[i] = WATER;
                                    }
                                }
                            }
                        }
                    }
                }

                // water and ice (ravine fissures stay open/dry with lava at the bottom)
                if col.height < SEA_LEVEL && col.ravine < 0.25 {
                    for y in col.height + 1..=SEA_LEVEL {
                        blocks[chunk_idx(lx, y as usize, lz)] = WATER;
                    }
                    if snowy {
                        blocks[chunk_idx(lx, SEA_LEVEL as usize, lz)] = ICE;
                    }
                }
                // icebergs in the frozen ocean
                if col.biome == Biome::FrozenOcean && col.height < SEA_LEVEL {
                    let berg = perlin2(wx as f32 * 0.024, wz as f32 * 0.024, s.wrapping_add(8100));
                    if berg > 0.30 {
                        let hh = (((berg - 0.30) * 14.0) as i32 + 1).min(6);
                        for y in SEA_LEVEL..=(SEA_LEVEL + hh).min(WORLD_HEIGHT as i32 - 2) {
                            blocks[chunk_idx(lx, y as usize, lz)] = if y == (SEA_LEVEL + hh).min(WORLD_HEIGHT as i32 - 2) { SNOW } else { ICE };
                        }
                    }
                }
            }
        }

        // ---- ore veins ----
        let ores: [(u8, u32, i32, i32, i32); 8] = [
            (COAL_ORE, 14, 8, 5, 96),
            (IRON_ORE, 10, 6, 5, 62),
            (COPPER_ORE, 9, 6, 6, 74),
            (GOLD_ORE, 3, 5, 5, 30),
            (DIAMOND_ORE, 2, 4, 4, 15),
            (REDSTONE_ORE, 8, 6, 5, 24),
            // building material veins (crafting + digging)
            (MARBLE, 7, 7, 18, 86),
            (SLATE, 8, 7, 6, 72),
        ];
        for (oi, &(ore, veins, size, ymin, ymax)) in ores.iter().enumerate() {
            for v in 0..veins {
                let hv = hash2(cx * 31 + v as i32, cz * 17 + oi as i32 * 7, s.wrapping_add(1200 + oi as u32));
                let mut x = (hv & 15) as i32;
                let mut z = ((hv >> 4) & 15) as i32;
                let mut y = ymin + ((hv >> 8) as i32 % (ymax - ymin + 1));
                let steps = 3 + ((hv >> 16) % size as u32) as i32;
                let mut rng = Rng::new(hv as u64);
                for _ in 0..steps {
                    if (0..CHUNK_SIZE as i32).contains(&x) && (0..CHUNK_SIZE as i32).contains(&z) && y > 2 && y < WORLD_HEIGHT as i32 {
                        let i = chunk_idx(x as usize, y as usize, z as usize);
                        if blocks[i] == STONE {
                            blocks[i] = ore;
                        }
                    }
                    match rng.int(6) {
                        0 => x += 1,
                        1 => x -= 1,
                        2 => y += 1,
                        3 => y -= 1,
                        4 => z += 1,
                        _ => z -= 1,
                    }
                }
            }
        }

        // ---- cave dressing: spikes, mushrooms, moss, rubble and tiny puddles ----
        // ---- richer caves: crystal geodes, vertical ore shafts, underground lakes, lava falls ----
        self.place_geodes(blocks, cx, cz, x0, z0, s);
        self.place_vertical_shafts(blocks, cx, cz, x0, z0, s);
        self.place_underground_lakes(blocks, cx, cz, x0, z0, s);
        self.place_lava_falls(blocks, cx, cz, x0, z0, s);
        self.place_cave_decor(blocks, cx, cz, x0, z0, &cols, s);
        self.place_underground_biomes(blocks, cx, cz, x0, z0, &cols, s);

        // ---- underground structures: dungeons and abandoned mineshafts ----
        self.place_dungeons(blocks, cx, cz, x0, z0);
        self.place_mineshafts(blocks, cx, cz, x0, z0);

        // ---- trees ----
        self.place_trees(blocks, cx, cz, x0, z0, &cols);
        // ---- rare giant oaks ----
        self.place_big_trees(blocks, cx, cz, x0, z0);
        // ---- big jungle trees ----
        self.place_jungle_trees(blocks, cx, cz, x0, z0);
        // ---- giant dark forest mushrooms ----
        self.place_dark_mushrooms(blocks, cx, cz, x0, z0);
        // ---- ice spikes (snowy plains / glacier) ----
        self.place_ice_spikes(blocks, cx, cz, x0, z0);
        // ---- crystal spires & moor boulders ----
        self.place_crystal_spires(blocks, cx, cz, x0, z0);
        self.place_moor_boulders(blocks, cx, cz, x0, z0);
        // ---- landmarks (watchtowers, pyramids) ----
        self.place_structures(blocks, cx, cz, x0, z0);
        // ---- new biome structures: swamp huts, woodland mansions, ruins ----
        self.place_new_structures(blocks, cx, cz, x0, z0);

        // ---- small plants and cacti ----
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let (h, biome, _) = cols[lz * CHUNK_SIZE + lx];
                if h + 1 >= WORLD_HEIGHT as i32 {
                    continue;
                }
                let wx = x0 + lx as i32;
                let wz = z0 + lz as i32;
                let top = blocks[chunk_idx(lx, h as usize, lz)];
                let above = chunk_idx(lx, (h + 1) as usize, lz);
                if blocks[above] != AIR {
                    continue;
                }
                let hv = hash2(wx, wz, s.wrapping_add(7777));
                let r = frand(hv);
                // flower meadows: low-frequency patches where one flower colour dominates
                let meadow = perlin2(wx as f32 * 0.02, wz as f32 * 0.02, s.wrapping_add(888));
                let flower_patch = perlin2(wx as f32 * 0.017, wz as f32 * 0.017, s.wrapping_add(889));
                match biome {
                    Biome::Plains if top == GRASS => {
                        let bloom = smoothstep(0.05, 0.45, meadow);
                        if r < 0.16 { blocks[above] = TALL_GRASS; }
                        else if r < 0.17 + 0.4 * bloom { blocks[above] = if flower_patch > 0.0 { POPPY } else { DANDELION }; }
                    }
                    Biome::Forest if top == GRASS => {
                        let bloom = smoothstep(0.12, 0.5, meadow);
                        if r < 0.085 { blocks[above] = TALL_GRASS; }
                        else if r < 0.09 + 0.32 * bloom { blocks[above] = if flower_patch > 0.0 { POPPY } else { DANDELION }; }
                    }
                    Biome::CherryGrove if top == GRASS => {
                        if r < 0.1 { blocks[above] = TALL_GRASS; }
                        else if r < 0.15 { blocks[above] = if hv & 1 == 0 { POPPY } else { DANDELION }; }
                        else if r < 0.19 { blocks[above] = FERN; }
                    }
                    Biome::Jungle if top == GRASS => {
                        if r < 0.2 { blocks[above] = TALL_GRASS; }
                        else if r < 0.34 { blocks[above] = FERN; }
                        else if r < 0.35 { blocks[above] = DANDELION; }
                    }
                    Biome::Savanna if top == SAVANNA_GRASS => {
                        if r < 0.22 { blocks[above] = DRY_GRASS; }
                    }
                    Biome::Taiga if top == PODZOL => {
                        if r < 0.12 { blocks[above] = FERN; }
                        else if r < 0.2 { blocks[above] = TALL_GRASS; }
                    }
                    Biome::Desert if top == SAND => {
                        if r < 0.007 {
                            let hgt = 1 + ((hv >> 8) % 3) as i32;
                            for dy in 1..=hgt {
                                let yy = h + 1 + dy;
                                if yy < WORLD_HEIGHT as i32 {
                                    blocks[chunk_idx(lx, yy as usize, lz)] = CACTUS;
                                }
                            }
                        } else if r < 0.015 {
                            blocks[above] = DEAD_BUSH;
                        }
                    }
                    Biome::Badlands if top == RED_SAND => {
                        if r < 0.012 { blocks[above] = DEAD_BUSH; }
                    }
                    Biome::Swamp if top == GRASS || top == MUD => {
                        if r < 0.22 { blocks[above] = TALL_GRASS; }
                        else if r < 0.32 { blocks[above] = DRY_GRASS; }
                        else if r < 0.36 { blocks[above] = FERN; }
                    }
                    Biome::DarkForest if top == PODZOL || top == GRASS => {
                        if r < 0.10 { blocks[above] = TALL_GRASS; }
                        else if r < 0.16 { blocks[above] = FERN; }
                    }
                    Biome::MushroomFields if top == MYCELIUM => {
                        if r < 0.06 { blocks[above] = if hv & 1 == 0 { GLOW_MUSHROOM } else { CAVE_MUSHROOM }; }
                    }
                    Biome::FlowerMeadow if top == GRASS => {
                        if r < 0.08 { blocks[above] = TALL_GRASS; }
                        else if r < 0.62 {
                            blocks[above] = match (hv >> 8) % 4 {
                                0 => POPPY, 1 => DANDELION, 2 => BLUE_FLOWER, _ => WHITE_FLOWER,
                            };
                        }
                    }
                    Biome::AutumnForest if top == PODZOL || top == GRASS => {
                        if r < 0.12 { blocks[above] = TALL_GRASS; }
                        else if r < 0.18 { blocks[above] = FERN; }
                        else if r < 0.22 { blocks[above] = if hv & 1 == 0 { BLUE_FLOWER } else { WHITE_FLOWER }; }
                    }
                    Biome::Moor if top == GRASS => {
                        if r < 0.26 { blocks[above] = DRY_GRASS; }
                        else if r < 0.36 { blocks[above] = TALL_GRASS; }
                        else if r < 0.44 { blocks[above] = BLUE_FLOWER; }
                        else if r < 0.48 { blocks[above] = WHITE_FLOWER; }
                        else if r < 0.50 { blocks[above] = POPPY; }
                    }
                    Biome::VolcanicWastes if top == STONE || top == GRAVEL || top == OBSIDIAN => {
                        if r < 0.018 { blocks[above] = DEAD_BUSH; }
                    }
                    Biome::GoldenSteppe if top == GRASS || top == SAVANNA_GRASS => {
                        if r < 0.30 { blocks[above] = DRY_GRASS; }
                        else if r < 0.42 { blocks[above] = TALL_GRASS; }
                        else if r < 0.55 {
                            blocks[above] = match (hv >> 8) % 4 {
                                0 => DANDELION, 1 => DANDELION, 2 => WHITE_FLOWER, _ => POPPY,
                            };
                        }
                    }
                    Biome::BirchGrove if top == GRASS => {
                        if r < 0.14 { blocks[above] = TALL_GRASS; }
                        else if r < 0.20 { blocks[above] = FERN; }
                        else if r < 0.31 {
                            blocks[above] = match (hv >> 8) % 4 {
                                0 => DANDELION, 1 => WHITE_FLOWER, 2 => BLUE_FLOWER, _ => POPPY,
                            };
                        }
                    }
                    Biome::CrystalFields if top == STONE || top == GRAVEL => {
                        if r < 0.035 { blocks[above] = AMETHYST_BLOCK; }
                    }
                    Biome::Glacier if top == SNOW || top == ICE => {
                        if r < 0.006 { blocks[above] = DEAD_BUSH; }
                    }
                    Biome::BambooJungle if top == GRASS => {
                        if r < 0.45 {
                            // dense bamboo stalks, 2-4 blocks tall
                            let hgt = 2 + ((hv >> 8) % 3) as i32;
                            for dy in 1..=hgt {
                                let yy = h + 1 + dy;
                                if yy < WORLD_HEIGHT as i32 && blocks[chunk_idx(lx, yy as usize, lz)] == AIR {
                                    blocks[chunk_idx(lx, yy as usize, lz)] = BAMBOO;
                                }
                            }
                        } else if r < 0.56 {
                            blocks[above] = TALL_GRASS;
                        } else if r < 0.62 {
                            blocks[above] = FERN;
                        }
                    }
                    _ => {}
                }
            }
        }

        // sea plants: kelp and seagrass on ocean floors
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let (h, biome, _) = cols[lz * CHUNK_SIZE + lx];
                if !matches!(biome, Biome::Ocean | Biome::FrozenOcean) || h + 2 > SEA_LEVEL {
                    continue;
                }
                let wx = x0 + lx as i32;
                let wz = z0 + lz as i32;
                let floor = blocks[chunk_idx(lx, h as usize, lz)];
                if !matches!(floor, SAND | GRAVEL) {
                    continue;
                }
                let hv = hash2(wx, wz, s.wrapping_add(8200));
                if frand(hv) >= 0.14 {
                    continue;
                }
                let max_h = (SEA_LEVEL - h - 1).clamp(1, 4);
                let kind = if frand(hv >> 11) < 0.35 { KELP } else { SEAGRASS };
                let tall = if kind == KELP { 1 + ((hv >> 16) % max_h as u32) as i32 } else { 1 };
                for dy in 1..=tall {
                    let y = h + dy;
                    if y >= SEA_LEVEL {
                        break;
                    }
                    let idx = chunk_idx(lx, y as usize, lz);
                    if blocks[idx] == WATER {
                        blocks[idx] = kind;
                    }
                }
            }
        }

        // player edits win over generation
        if let Some(map) = edits {
            for (&idx, &id) in map {
                if (idx as usize) < blocks.len() {
                    blocks[idx as usize] = id;
                }
            }
        }

        chunk.dirty = true;
        chunk
    }

    fn place_trees(&self, blocks: &mut [u8], cx: i32, cz: i32, x0: i32, z0: i32, cols: &[(i32, Biome, f32); CHUNK_SIZE * CHUNK_SIZE]) {
        let _ = cols;
        let s = self.seed;
        let gx0 = (x0 - 3).div_euclid(4) - 1;
        let gx1 = (x0 + CHUNK_SIZE as i32 + 3).div_euclid(4);
        let gz0 = (z0 - 3).div_euclid(4) - 1;
        let gz1 = (z0 + CHUNK_SIZE as i32 + 3).div_euclid(4);
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                let hv = hash2(gx, gz, s.wrapping_add(900));
                let wx = gx * 4 + (hv % 3) as i32;
                let wz = gz * 4 + ((hv >> 3) % 3) as i32;
                let col = self.column_info(wx, wz);
                if col.height <= SEA_LEVEL + 1 || col.height > WORLD_HEIGHT as i32 - 14 || col.canyon > 0.3 || col.ravine > 0.25 {
                    continue;
                }
                // low-frequency density field: dense woods alternate with glades and meadows
                let den = perlin2(wx as f32 * 0.016, wz as f32 * 0.016, s.wrapping_add(880))
                    + perlin2(wx as f32 * 0.045, wz as f32 * 0.045, s.wrapping_add(881)) * 0.4;
                let prob = match col.biome {
                    Biome::Forest => 0.8 * smoothstep(-0.3, 0.15, den),
                    Biome::DarkForest => 0.82 * smoothstep(-0.35, 0.1, den),
                    Biome::Swamp => 0.22 * smoothstep(-0.3, 0.2, den),
                    Biome::Plains => 0.03 + 0.2 * smoothstep(0.18, 0.55, den),
                    Biome::CherryGrove => 0.45 * (0.5 + 0.5 * smoothstep(-0.3, 0.2, den)),
                    Biome::Savanna => 0.24 * smoothstep(-0.35, 0.2, den),
                    Biome::Snowy => 0.05,
                    Biome::Taiga => 0.68 * smoothstep(-0.35, 0.2, den),
                    Biome::Mountains => 0.1,
                    Biome::BambooJungle => 0.06,
                    Biome::FlowerMeadow => 0.05,
                    Biome::AutumnForest => 0.75 * smoothstep(-0.35, 0.15, den),
                    Biome::BirchGrove => 0.58 * smoothstep(-0.4, 0.15, den),
                    Biome::Moor => 0.05 * smoothstep(-0.2, 0.3, den),
                    Biome::GoldenSteppe => 0.10 * smoothstep(-0.2, 0.3, den),
                    Biome::VolcanicWastes => 0.0,
                    Biome::Glacier => 0.0,
                    Biome::CrystalFields => 0.0,
                    _ => 0.0,
                };
                let r = frand(hv >> 9);
                if r >= prob {
                    continue;
                }
                let kind = hv >> 20;
                let h = col.height;
                let top = h;
                match col.biome {
                    Biome::CherryGrove => {
                        let trunk_h = 4 + (kind % 3) as i32;
                        for y in 1..=trunk_h {
                            self.stamp(blocks, cx, cz, wx, h + y, wz, CHERRY_LOG, true);
                        }
                        let t = top + trunk_h;
                        for (dy, rad) in [(-2i32, 2i32), (-1, 3), (0, 2), (1, 1)] {
                            let y = t + dy;
                            for dz in -rad..=rad {
                                for dx in -rad..=rad {
                                    let d2 = dx * dx + dz * dz;
                                    if rad == 3 && d2 > 6 { continue; }
                                    if rad == 2 && d2 > 5 { continue; }
                                    if d2 > rad * rad + 1 { continue; }
                                    self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, CHERRY_LEAVES, false);
                                }
                            }
                        }
                    }
                    Biome::Savanna => {
                        // flat-topped acacia
                        let trunk_h = 4 + (kind % 2) as i32;
                        for y in 1..=trunk_h {
                            self.stamp(blocks, cx, cz, wx, h + y, wz, OAK_LOG, true);
                        }
                        let t = top + trunk_h;
                        for dz in -2..=2i32 {
                            for dx in -2..=2i32 {
                                if dx.abs() == 2 && dz.abs() == 2 { continue; }
                                self.stamp(blocks, cx, cz, wx + dx, t, wz + dz, ACACIA_LEAVES, false);
                                if dx.abs() <= 1 && dz.abs() <= 1 {
                                    self.stamp(blocks, cx, cz, wx + dx, t + 1, wz + dz, ACACIA_LEAVES, false);
                                }
                            }
                        }
                    }
                    Biome::DarkForest => {
                        // thick dark oak: 2x2 trunk and a broad heavy crown
                        let trunk_h = 5 + (kind % 3) as i32;
                        for y in 1..=trunk_h {
                            for (ox, oz) in [(0i32, 0i32), (1, 0), (0, 1), (1, 1)] {
                                self.stamp(blocks, cx, cz, wx + ox, h + y, wz + oz, OAK_LOG, true);
                            }
                        }
                        let t = top + trunk_h;
                        for (dy, rad) in [(-1i32, 2i32), (0, 3), (1, 3), (2, 2), (3, 1)] {
                            self.leaf_layer(blocks, cx, cz, wx, t + dy, wz, rad, true, OAK_LEAVES);
                        }
                    }
                    Biome::Swamp => {
                        // swamp oak: tall trunk, wide flat crown with hanging leaf curtains
                        let trunk_h = 4 + (kind % 2) as i32;
                        for y in 1..=trunk_h {
                            self.stamp(blocks, cx, cz, wx, h + y, wz, OAK_LOG, true);
                        }
                        let t = top + trunk_h;
                        for dz in -3..=3i32 {
                            for dx in -3..=3i32 {
                                if dx * dx + dz * dz <= 10 {
                                    self.stamp(blocks, cx, cz, wx + dx, t, wz + dz, OAK_LEAVES, false);
                                }
                            }
                        }
                        for dz in -2..=2i32 {
                            for dx in -2..=2i32 {
                                if dx * dx + dz * dz <= 5 && (dx + dz) % 2 == 0 {
                                    self.stamp(blocks, cx, cz, wx + dx, t + 1, wz + dz, OAK_LEAVES, false);
                                }
                                if (dx.abs() == 2 || dz.abs() == 2) && (dx + dz).rem_euclid(3) == 0 {
                                    let hang = 1 + (kind as i32 + dx + dz).rem_euclid(2);
                                    for k in 1..=hang {
                                        self.stamp(blocks, cx, cz, wx + dx, t - k, wz + dz, OAK_LEAVES, false);
                                    }
                                }
                            }
                        }
                    }
                    Biome::AutumnForest => {
                        let trunk_h = 4 + (kind % 3) as i32;
                        for y in 1..=trunk_h {
                            self.stamp(blocks, cx, cz, wx, h + y, wz, AUTUMN_LOG, true);
                        }
                        let t = top + trunk_h;
                        let shapes: [&[(i32, i32, bool)]; 3] = [
                            &[(-2, 2, true), (-1, 2, true), (0, 1, true), (1, 1, true)],
                            &[(-2, 2, false), (-1, 3, true), (0, 2, true), (1, 1, true)],
                            &[(-1, 2, true), (0, 2, false), (1, 1, true), (2, 1, true)],
                        ];
                        let shape = ((kind >> 4) % 3) as usize;
                        for &(dy, rad, round) in shapes[shape] {
                            self.leaf_layer(blocks, cx, cz, wx, t + dy, wz, rad, round, AUTUMN_LEAVES);
                        }
                    }
                    Biome::Taiga | Biome::Snowy | Biome::Mountains => {
                        let trunk_h = 5 + (kind % 3) as i32;
                        let (trunk_id, leaf_id) = if col.biome == Biome::Snowy || col.biome == Biome::Mountains {
                            (OAK_LOG, OAK_LEAVES)
                        } else {
                            (OAK_LOG, OAK_LEAVES)
                        };
                        for y in 1..=trunk_h {
                            self.stamp(blocks, cx, cz, wx, h + y, wz, trunk_id, true);
                        }
                        let t = top + trunk_h;
                        for (dy, rad) in [(0i32, 0i32), (1, 1), (2, 1), (3, 2), (4, 2), (5, 2)] {
                            let y = t + 1 - dy;
                            if dy == 5 && trunk_h < 6 { continue; }
                            for dz in -rad..=rad {
                                for dx in -rad..=rad {
                                    if rad >= 2 && dx.abs() == rad && dz.abs() == rad { continue; }
                                    if dx * dx + dz * dz > rad * rad + 1 { continue; }
                                    self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, leaf_id, false);
                                }
                            }
                        }
                    }
                    _ => {
                        // oak / birch: several crown shapes and birch patches so a forest
                        // doesn't read as one flat green carpet from the air
                        let birch_patch = perlin2(wx as f32 * 0.019, wz as f32 * 0.019, s.wrapping_add(882));
                        let is_birch = if col.biome == Biome::BirchGrove {
                            true
                        } else if col.biome == Biome::Forest {
                            birch_patch > 0.12
                        } else {
                            kind % 4 == 0
                        };
                        let (trunk_id, leaf_id) = if is_birch { (BIRCH_LOG, BIRCH_LEAVES) } else { (OAK_LOG, OAK_LEAVES) };
                        let shapes: [&[(i32, i32, bool)]; 5] = [
                            &[(-2, 2, true), (-1, 2, true), (0, 1, true), (1, 1, true)],               // classic round oak
                            &[(-2, 2, true), (-1, 2, true), (0, 2, false), (1, 1, true), (2, 1, true)], // tall oak
                            &[(-2, 2, false), (-1, 3, true), (0, 2, true), (1, 1, true)],              // wide old oak
                            &[(-1, 2, true), (0, 2, false), (1, 1, true), (2, 1, true)],               // slender birch
                            &[(0, 2, true), (1, 1, true)],                                             // small young tree
                        ];
                        let shape = if is_birch { 3usize } else { ((kind >> 4) % 5) as usize };
                        let trunk_h = match shape {
                            0 => 4 + (kind % 2) as i32,
                            1 => 6 + (kind % 2) as i32,
                            2 => 4 + (kind % 2) as i32,
                            3 => 5 + (kind % 3) as i32,
                            _ => 3,
                        };
                        for y in 1..=trunk_h {
                            self.stamp(blocks, cx, cz, wx, h + y, wz, trunk_id, true);
                        }
                        let t = top + trunk_h;
                        for &(dy, rad, round) in shapes[shape] {
                            self.leaf_layer(blocks, cx, cz, wx, t + dy, wz, rad, round, leaf_id);
                        }
                    }
                }
            }
        }
    }

    /// One horizontal crown layer: `round` trims corners into a disc/plus, otherwise only the
    /// exact square corners of wide layers are cut (classic blocky crown).
    fn leaf_layer(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, y: i32, wz: i32, rad: i32, round: bool, leaf: u8) {
        for dz in -rad..=rad {
            for dx in -rad..=rad {
                let d2 = dx * dx + dz * dz;
                if round && d2 > rad * rad + (if rad >= 2 { 1 } else { 0 }) {
                    continue;
                }
                if !round && rad >= 2 && dx.abs() == rad && dz.abs() == rad {
                    continue;
                }
                self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, leaf, false);
            }
        }
    }

    /// Rare giant oaks: 2x2 trunks 8-11 blocks tall with a broad ragged multi-tier crown.
    /// They break the uniform canopy height and stay visible from far away.
    fn place_big_trees(&self, blocks: &mut [u8], cx: i32, cz: i32, x0: i32, z0: i32) {
        let s = self.seed;
        let cell = 13i32;
        let gx0 = (x0 - 16).div_euclid(cell);
        let gx1 = (x0 + CHUNK_SIZE as i32 + 8).div_euclid(cell);
        let gz0 = (z0 - 16).div_euclid(cell);
        let gz1 = (z0 + CHUNK_SIZE as i32 + 8).div_euclid(cell);
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                let hv = hash2(gx, gz, s.wrapping_add(2600));
                let wx = gx * cell + 2 + (hv % 9) as i32;
                let wz = gz * cell + 2 + ((hv >> 4) % 9) as i32;
                let col = self.column_info(wx, wz);
                let grove = perlin2(wx as f32 * 0.012, wz as f32 * 0.012, s.wrapping_add(883));
                if !matches!(col.biome, Biome::Forest | Biome::Taiga | Biome::Plains | Biome::CherryGrove)
                    || col.height <= SEA_LEVEL + 1
                    || col.height > WORLD_HEIGHT as i32 - 26
                    || frand(hv >> 8) > 0.65 * smoothstep(-0.1, 0.45, grove)
                {
                    continue;
                }
                let h = col.height;
                let mut hb = h;
                for (dx, dz) in [(1, 0), (0, 1), (1, 1)] {
                    hb = hb.min(self.column_info(wx + dx, wz + dz).height);
                }
                if hb <= SEA_LEVEL + 1 {
                    continue;
                }
                let trunk_h = 8 + ((hv >> 12) % 4) as i32;
                let t = h + trunk_h;
                for y in (hb + 1)..=t {
                    for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, OAK_LOG, true);
                    }
                }
                for (dy, rad) in [(-4i32, 2i32), (-3, 3), (-2, 4), (-1, 4), (0, 3), (1, 2), (2, 1)] {
                    let y = t + dy;
                    for dz in -rad..=rad {
                        for dx in -rad..=rad {
                            let d2 = dx * dx + dz * dz;
                            if d2 > rad * rad + 1 {
                                continue;
                            }
                            // ragged rim: drop some outer clumps so the silhouette is irregular
                            if d2 > (rad - 1) * (rad - 1)
                                && hash3(wx + dx, y, wz + dz, s.wrapping_add(2610)) % 5 == 0
                            {
                                continue;
                            }
                            self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, OAK_LEAVES, false);
                        }
                    }
                }
            }
        }
    }

    fn place_jungle_trees(&self, blocks: &mut [u8], cx: i32, cz: i32, x0: i32, z0: i32) {
        let s = self.seed;
        let gx0 = (x0 - 4).div_euclid(6) - 1;
        let gx1 = (x0 + CHUNK_SIZE as i32 + 4).div_euclid(6);
        let gz0 = (z0 - 4).div_euclid(6) - 1;
        let gz1 = (z0 + CHUNK_SIZE as i32 + 4).div_euclid(6);
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                let hv = hash2(gx, gz, s.wrapping_add(1900));
                if frand(hv) > 0.5 {
                    continue;
                }
                let wx = gx * 6 + 1 + (hv % 4) as i32;
                let wz = gz * 6 + 1 + ((hv >> 4) % 4) as i32;
                let col = self.column_info(wx, wz);
                if col.biome != Biome::Jungle || col.height <= SEA_LEVEL + 1 || col.height > WORLD_HEIGHT as i32 - 18 {
                    continue;
                }
                let h = col.height;
                let trunk_h = 7 + ((hv >> 8) % 5) as i32;
                for y in 1..=trunk_h {
                    self.stamp(blocks, cx, cz, wx, h + y, wz, JUNGLE_LOG, true);
                }
                let t = h + trunk_h;
                for (dy, rad) in [(-4i32, 1i32), (-3, 2), (-2, 3), (-1, 3), (0, 2), (1, 1)] {
                    let y = t + dy;
                    for dz in -rad..=rad {
                        for dx in -rad..=rad {
                            let d2 = dx * dx + dz * dz;
                            if rad == 3 && d2 > 8 { continue; }
                            if rad == 2 && d2 > 5 { continue; }
                            if d2 > rad * rad + 1 { continue; }
                            if hash3(wx + dx, y, wz + dz, s.wrapping_add(1999)) % 9 == 0 && d2 > 2 { continue; }
                            self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, JUNGLE_LEAVES, false);
                        }
                    }
                }
            }
        }
    }

    /// Amethyst spires rising from the ground in Crystal Fields.
    fn place_crystal_spires(&self, blocks: &mut [u8], cx: i32, cz: i32, x0: i32, z0: i32) {
        let s = self.seed;
        let cell = 7i32;
        let gx0 = (x0 - 4).div_euclid(cell) - 1;
        let gx1 = (x0 + CHUNK_SIZE as i32 + 4).div_euclid(cell);
        let gz0 = (z0 - 4).div_euclid(cell) - 1;
        let gz1 = (z0 + CHUNK_SIZE as i32 + 4).div_euclid(cell);
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                let hv = hash2(gx, gz, s.wrapping_add(3260));
                if frand(hv) > 0.38 {
                    continue;
                }
                let wx = gx * cell + 1 + (hv % 5) as i32;
                let wz = gz * cell + 1 + ((hv >> 3) % 5) as i32;
                let col = self.column_info(wx, wz);
                if col.biome != Biome::CrystalFields || col.height <= SEA_LEVEL + 1 || col.height > WORLD_HEIGHT as i32 - 16 {
                    continue;
                }
                let h = col.height;
                let tall = 2 + ((hv >> 8) % 4) as i32;
                let wide = ((hv >> 12) % 3) as i32; // 0 single, 1-2 cross/plus cluster
                for ly in 0..tall {
                    let id = if ly == tall - 1 { AMETHYST_BLOCK } else if ly == 0 { GEODE_SHELL } else { AMETHYST_BLOCK };
                    self.stamp(blocks, cx, cz, wx, h + 1 + ly, wz, id, false);
                }
                if wide > 0 {
                    for &(dx, dz) in &[(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                        if wide == 1 && (dx == -1 || dz == -1) {
                            continue;
                        }
                        let gx2 = wx + dx;
                        let gz2 = wz + dz;
                        if self.column_info(gx2, gz2).biome != Biome::CrystalFields {
                            continue;
                        }
                        let th = 1 + ((hv >> (14 + (dx + dz).abs() as u32)) % 2) as i32;
                        for ly in 0..th {
                            self.stamp(blocks, cx, cz, gx2, h + 1 + ly, gz2, AMETHYST_BLOCK, false);
                        }
                    }
                }
                if tall >= 4 {
                    self.stamp(blocks, cx, cz, wx, h + tall, wz, SEA_LANTERN, false);
                }
            }
        }
    }

    /// Weathered boulder clusters scattered across the Moor.
    fn place_moor_boulders(&self, blocks: &mut [u8], cx: i32, cz: i32, x0: i32, z0: i32) {
        let s = self.seed;
        let cell = 9i32;
        let gx0 = (x0 - 4).div_euclid(cell) - 1;
        let gx1 = (x0 + CHUNK_SIZE as i32 + 4).div_euclid(cell);
        let gz0 = (z0 - 4).div_euclid(cell) - 1;
        let gz1 = (z0 + CHUNK_SIZE as i32 + 4).div_euclid(cell);
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                let hv = hash2(gx, gz, s.wrapping_add(3270));
                if frand(hv) > 0.42 {
                    continue;
                }
                let wx = gx * cell + 2 + (hv % 5) as i32;
                let wz = gz * cell + 2 + ((hv >> 3) % 5) as i32;
                let col = self.column_info(wx, wz);
                if col.biome != Biome::Moor || col.height <= SEA_LEVEL + 1 || col.height > WORLD_HEIGHT as i32 - 12 {
                    continue;
                }
                let h = col.height;
                let blocks_n = 2 + ((hv >> 8) % 4) as i32;
                let mut rng = Rng::new(hv as u64);
                for k in 0..blocks_n {
                    let dx = if k == 0 { 0 } else { rng.int(3) - 1 };
                    let dz = if k == 0 { 0 } else { rng.int(3) - 1 };
                    if dx == 0 && dz == 0 && k > 0 {
                        continue;
                    }
                    let c2 = self.column_info(wx + dx, wz + dz);
                    if c2.biome != Biome::Moor || c2.height <= SEA_LEVEL + 1 {
                        continue;
                    }
                    let base_h = c2.height;
                    let hh = 1 + rng.int(2);
                    for ly in 0..hh {
                        let mossy = hash3(wx + dx, base_h + ly, wz + dz, s) % 100 < 30;
                        self.stamp(blocks, cx, cz, wx + dx, base_h + 1 + ly, wz + dz, if mossy { MOSSY_COBBLE } else { COBBLE }, false);
                    }
                }
            }
        }
    }

    fn place_ice_spikes(&self, blocks: &mut [u8], cx: i32, cz: i32, x0: i32, z0: i32) {
        let s = self.seed;
        let gx0 = (x0 - 2).div_euclid(8) - 1;
        let gx1 = (x0 + CHUNK_SIZE as i32 + 2).div_euclid(8);
        let gz0 = (z0 - 2).div_euclid(8) - 1;
        let gz1 = (z0 + CHUNK_SIZE as i32 + 2).div_euclid(8);
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                let hv = hash2(gx, gz, s.wrapping_add(2400));
                if frand(hv) > 0.42 {
                    continue;
                }
                let wx = gx * 8 + 2 + (hv % 4) as i32;
                let wz = gz * 8 + 2 + ((hv >> 4) % 4) as i32;
                let col = self.column_info(wx, wz);
                if !matches!(col.biome, Biome::Snowy | Biome::Glacier) || col.height <= SEA_LEVEL + 1 || col.height > WORLD_HEIGHT as i32 - 16 {
                    continue;
                }
                let h = col.height;
                let tall = 5 + ((hv >> 8) % 7) as i32;
                let base = 1 + ((hv >> 12) % 2) as i32; // 1 or 2
                for ly in 0..tall {
                    let rad: i32 = if ly == 0 { base } else if ly < tall / 2 && base == 2 { 1 } else { 0 };
                    let id = if ly == tall - 1 { ICE } else { SNOW };
                    for dz in -rad..=rad {
                        for dx in -rad..=rad {
                            if rad > 0 && dx.abs() == rad && dz.abs() == rad { continue; }
                            self.stamp(blocks, cx, cz, wx + dx, h + 1 + ly, wz + dz, id, false);
                        }
                    }
                }
            }
        }
    }

    /// Nether chunk: bedrock floor/ceiling, netherrack body with 3D-noise caverns, lava sea below
    /// y 32, soul sand patches, quartz veins, hanging glowstone and rare brick fortresses.
    /// Height of the floating End island (or None in the void outside islands).
    pub fn end_height(&self, x: i32, z: i32) -> Option<i32> {
        let s = self.seed;
        let fx = x as f32;
        let fz = z as f32;
        let dist = (fx * fx + fz * fz).sqrt();
        if dist <= 46.0 {
            return Some(82 - (dist * 0.18) as i32);
        }
        if dist > 70.0 && dist < 230.0 {
            let isl = perlin2(fx * 0.012, fz * 0.012, s.wrapping_add(8400));
            if isl > 0.42 {
                return Some(78 - ((dist - 70.0) * 0.04) as i32);
            }
        }
        None
    }

    /// Height of the floating sky island at (x, z) in the Aether, or None over the void.
    pub fn aether_height(&self, x: i32, z: i32) -> Option<i32> {
        let s = self.seed;
        let fx = x as f32;
        let fz = z as f32;
        let d = (fx * fx + fz * fz).sqrt();
        // guaranteed central spawn island around the return portal
        if d < 34.0 {
            let edge = 1.0 - (d / 34.0).powi(2);
            let top = 78.0 + edge * 6.0 + perlin2(fx * 0.08, fz * 0.08, s.wrapping_add(9104)) * 1.2;
            return Some((top.round() as i32).clamp(60, 108));
        }
        let warp = perlin2(fx * 0.018, fz * 0.018, s.wrapping_add(9101)) * 18.0;
        let cont = fbm2((fx + warp) * 0.0052, (fz + warp) * 0.0052, 2, s.wrapping_add(9100));
        let detail = fbm2(fx * 0.021, fz * 0.021, 3, s.wrapping_add(9102));
        let val = cont + detail * 0.28;
        if val < 0.16 {
            return None;
        }
        let top = 70.0 + (val - 0.16) * 44.0 + perlin2(fx * 0.06, fz * 0.06, s.wrapping_add(9103)) * 2.5;
        Some((top.round() as i32).clamp(46, 112))
    }

    fn generate_aether_chunk(&self, cx: i32, cz: i32, edits: Option<&HashMap<u16, u8>>) -> Chunk {
        let mut chunk = Chunk::new();
        let blocks = &mut chunk.blocks;
        let s = self.seed;
        let x0 = cx * CHUNK_SIZE as i32;
        let z0 = cz * CHUNK_SIZE as i32;
        let mut tops = [[None::<i32>; CHUNK_SIZE]; CHUNK_SIZE];
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let wx = x0 + lx as i32;
                let wz = z0 + lz as i32;
                let Some(top) = self.aether_height(wx, wz) else { continue };
                tops[lz][lx] = Some(top);
                let thick = 4 + ((hash2(wx >> 2, wz >> 2, s.wrapping_add(9110)) % 4) as i32);
                let bottom = (top - thick - if top > 84 { 3 } else { 0 }).max(24);
                for y in bottom..=top {
                    let i = chunk_idx(lx, y as usize, lz);
                    let id = if y == top {
                        AETHER_GRASS
                    } else if y >= bottom + 1 && hash3(wx, y, wz, s.wrapping_add(9111)) % 210 == 0 {
                        AETHER_ORE
                    } else {
                        AETHER_STONE
                    };
                    blocks[i] = id;
                }
                // hanging crystals / glowstone under some island edges
                if hash3(wx, bottom, wz, s.wrapping_add(9112)) % 160 == 0 && bottom > 27 {
                    let yy = bottom - 1;
                    blocks[chunk_idx(lx, yy as usize, lz)] = if hash3(wx, yy, wz, s.wrapping_add(9113)) % 2 == 0 {
                        AMETHYST_BLOCK
                    } else {
                        GLOWSTONE
                    };
                    if hash3(wx, yy, wz, s.wrapping_add(9114)) % 3 == 0 && yy > 27 {
                        blocks[chunk_idx(lx, (yy - 1) as usize, lz)] = AMETHYST_BLOCK;
                    }
                }
            }
        }
        // return portal on the central island (0, top+1, 0)
        if x0 <= 0 && x0 + CHUNK_SIZE as i32 > 0 && z0 <= 0 && z0 + CHUNK_SIZE as i32 > 0 {
            if let Some(top) = self.aether_height(0, 0) {
                for dz in -1..=1i32 {
                    for dx in -1..=1i32 {
                        let id = if dx == 0 && dz == 0 { AETHER_PORTAL } else { AETHER_STONE };
                        self.stamp(blocks, cx, cz, dx, top + 1, dz, id, true);
                        self.stamp(blocks, cx, cz, dx, top + 2, dz, AIR, true);
                    }
                }
                for &(dx, dz) in &[(-2i32, -2i32), (2, -2), (-2, 2), (2, 2)] {
                    for y in 1..=2 {
                        self.stamp(blocks, cx, cz, dx, top + y, dz, OAK_FENCE, true);
                    }
                    self.stamp(blocks, cx, cz, dx, top + 3, dz, GLOWSTONE, true);
                }
            }
        }
        // sky trees (cherry logs / leaves) on a 7-block grid
        let gx0 = (x0 - 3).div_euclid(7) - 1;
        let gx1 = (x0 + CHUNK_SIZE as i32 + 3).div_euclid(7);
        let gz0 = (z0 - 3).div_euclid(7) - 1;
        let gz1 = (z0 + CHUNK_SIZE as i32 + 3).div_euclid(7);
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                let hv = hash2(gx, gz, s.wrapping_add(9120));
                if (hv % 3) == 0 && frand(hv >> 8) > 0.45 {
                    continue;
                }
                let wx = gx * 7 + (hv % 4) as i32 + 1;
                let wz = gz * 7 + ((hv >> 4) % 4) as i32 + 1;
                let Some(top) = self.aether_height(wx, wz) else { continue };
                if self.aether_height(wx + 2, wz).is_none() || self.aether_height(wx - 2, wz).is_none() {
                    continue;
                }
                let th = 4 + ((hv >> 10) % 3) as i32;
                for y in 1..=th {
                    self.stamp(blocks, cx, cz, wx, top + y, wz, CHERRY_LOG, true);
                }
                let t = top + th;
                for (dy, rad) in [(-1i32, 2i32), (0, 3), (1, 2)] {
                    for dz in -rad..=rad {
                        for dx in -rad..=rad {
                            let d2 = dx * dx + dz * dz;
                            if rad == 3 && d2 > 6 {
                                continue;
                            }
                            if rad == 2 && d2 > 5 {
                                continue;
                            }
                            self.stamp(blocks, cx, cz, wx + dx, t + dy, wz + dz, CHERRY_LEAVES, false);
                        }
                    }
                }
            }
        }
        // small crystal clusters, flowers and glow mushrooms on the grass
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let Some(top) = tops[lz][lx] else { continue };
                if top + 4 >= WORLD_HEIGHT as i32 {
                    continue;
                }
                if blocks[chunk_idx(lx, top as usize, lz)] != AETHER_GRASS {
                    continue;
                }
                if blocks[chunk_idx(lx, (top + 1) as usize, lz)] != AIR {
                    continue;
                }
                let wx = x0 + lx as i32;
                let wz = z0 + lz as i32;
                let hv = hash2(wx, wz, s.wrapping_add(9130));
                let r = frand(hv);
                if r < 0.012 {
                    let hh = 1 + (hv >> 8) % 3;
                    for ly in 1..=hh as i32 {
                        if top + 1 + ly < WORLD_HEIGHT as i32 {
                            blocks[chunk_idx(lx, (top + 1 + ly) as usize, lz)] =
                                if ly as u32 == hh { AMETHYST_BLOCK } else { GEODE_SHELL };
                        }
                    }
                } else if r < 0.06 {
                    blocks[chunk_idx(lx, (top + 1) as usize, lz)] =
                        if hv & 1 == 0 { WHITE_FLOWER } else { BLUE_FLOWER };
                } else if r < 0.10 {
                    blocks[chunk_idx(lx, (top + 1) as usize, lz)] =
                        if hv & 1 == 0 { TALL_GRASS } else { GLOW_MUSHROOM };
                }
            }
        }
        if let Some(map) = edits {
            for (&idx, &id) in map {
                if (idx as usize) < blocks.len() {
                    blocks[idx as usize] = id;
                }
            }
        }
        chunk.dirty = true;
        chunk
    }

    fn generate_end_chunk(&self, cx: i32, cz: i32, edits: Option<&HashMap<u16, u8>>) -> Chunk {
        let mut chunk = Chunk::new();
        let blocks = &mut chunk.blocks;
        let s = self.seed;
        let x0 = cx * CHUNK_SIZE as i32;
        let z0 = cz * CHUNK_SIZE as i32;
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let wx = x0 + lx as i32;
                let wz = z0 + lz as i32;
                if let Some(top) = self.end_height(wx, wz) {
                    let dist = ((wx * wx + wz * wz) as f32).sqrt();
                    let thickness = if dist <= 46.0 { 7 + (dist * 0.22) as i32 } else { 6 };
                    let bottom = (top - thickness).max(1);
                    for y in bottom..=top {
                        let i = chunk_idx(lx, y as usize, lz);
                        blocks[i] = END_STONE;
                    }
                    // porous end stone holes near the underside edge
                    if hash3(wx, top, wz, s.wrapping_add(8500)) % 97 == 0 && top > bottom + 2 {
                        let i = chunk_idx(lx, (top - 1) as usize, lz);
                        blocks[i] = AIR;
                    }
                }
            }
        }
        let glow = |blocks: &mut [u8], x: i32, y: i32, z: i32, id: u8| {
            self.stamp(blocks, cx, cz, x, y, z, id, true);
        };
        // four obsidian pillars around the centre
        for &(px, pz) in &[(18i32, 0i32), (-18, 0), (0, 18), (0, -18)] {
            if px + 1 < x0 || px - 1 >= x0 + CHUNK_SIZE as i32 || pz + 1 < z0 || pz - 1 >= z0 + CHUNK_SIZE as i32 {
                continue;
            }
            let base = self.end_height(px, pz).unwrap_or(78);
            let tall = 12 + (hash2(px, pz, s.wrapping_add(8510)) % 10) as i32;
            for y in base + 1..=(base + tall).min(WORLD_HEIGHT as i32 - 2) {
                for dz in -1..=1i32 {
                    for dx in -1..=1i32 {
                        if dx == 0 || dz == 0 {
                            glow(blocks, px + dx, y, pz + dz, OBSIDIAN);
                        }
                    }
                }
            }
            glow(blocks, px, base + tall + 1, pz, GLOWSTONE);
        }
        // exit portal on the central island
        if x0 <= 2 && x0 + CHUNK_SIZE as i32 > -3 && z0 <= 2 && z0 + CHUNK_SIZE as i32 > -3 {
            let top = self.end_height(0, 0).unwrap_or(82);
            for dz in -2..=2i32 {
                for dx in -2..=2i32 {
                    if dx.abs() == 2 || dz.abs() == 2 {
                        glow(blocks, dx, top + 1, dz, END_STONE);
                    } else if dx == 0 && dz == 0 {
                        glow(blocks, 0, top + 1, 0, END_PORTAL);
                    } else {
                        glow(blocks, dx, top + 1, dz, AIR);
                    }
                }
            }
            for &(dx, dz) in &[(-2, -2), (2, -2), (-2, 2), (2, 2)] {
                glow(blocks, dx, top + 2, dz, OBSIDIAN);
            }
        }
        if let Some(map) = edits {
            for (&idx, &id) in map {
                if (idx as usize) < blocks.len() {
                    blocks[idx as usize] = id;
                }
            }
        }
        chunk.dirty = true;
        chunk
    }

    fn generate_nether_chunk(&self, cx: i32, cz: i32, edits: Option<&HashMap<u16, u8>>) -> Chunk {
        let mut chunk = Chunk::new();
        let blocks = &mut chunk.blocks;
        let s = self.seed;
        let x0 = cx * CHUNK_SIZE as i32;
        let z0 = cz * CHUNK_SIZE as i32;
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let wx = x0 + lx as i32;
                let wz = z0 + lz as i32;
                let fx = wx as f32;
                let fz = wz as f32;
                for y in 0..WORLD_HEIGHT as i32 {
                    let id = if y <= 1 {
                        BEDROCK
                    } else if y <= 3 && hash3(wx, y, wz, s.wrapping_add(9311)) % 5 < (4 - y as u32) {
                        BEDROCK
                    } else if y >= 126 {
                        BEDROCK
                    } else if y == 125 && hash3(wx, y, wz, s.wrapping_add(9312)) % 3 != 0 {
                        BEDROCK
                    } else {
                        let n = perlin3(fx * 0.022, y as f32 * 0.045, fz * 0.022, s.wrapping_add(9101))
                            + perlin3(fx * 0.055, y as f32 * 0.10, fz * 0.055, s.wrapping_add(9102)) * 0.45;
                        let mut b = if y < 6 || y > 122 {
                            NETHERRACK
                        } else if n < -0.10 {
                            AIR
                        } else {
                            NETHERRACK
                        };
                        if b == AIR && y <= 31 {
                            b = LAVA;
                        }
                        b
                    };
                    blocks[chunk_idx(lx, y as usize, lz)] = id;
                }
                // soul sand patches on cave floors in the 32..46 band
                if perlin2(fx * 0.06, fz * 0.06, s.wrapping_add(9203)) > 0.30 {
                    for y in 32..=46usize {
                        let i = chunk_idx(lx, y, lz);
                        let above = chunk_idx(lx, y + 1, lz);
                        if blocks[i] == NETHERRACK && blocks[above] == AIR {
                            blocks[i] = SOUL_SAND;
                            if y > 32 && blocks[chunk_idx(lx, y - 1, lz)] == NETHERRACK {
                                blocks[chunk_idx(lx, y - 1, lz)] = SOUL_SAND;
                            }
                        }
                    }
                }
            }
        }
        // quartz ore veins
        let mut rng = Rng::new((hash2(cx, cz, s.wrapping_add(9301)) as u64) | 1);
        for _ in 0..6 {
            let mut px = rng.int(16) as i32;
            let mut pz = rng.int(16) as i32;
            let mut py = 6 + rng.int(112) as i32;
            for _ in 0..(3 + rng.int(4)) {
                if (0..16).contains(&px) && (0..16).contains(&pz) && (0..WORLD_HEIGHT as i32).contains(&py) {
                    let i = chunk_idx(px as usize, py as usize, pz as usize);
                    if blocks[i] == NETHERRACK {
                        blocks[i] = NETHER_QUARTZ_ORE;
                    }
                }
                match rng.int(3) {
                    0 => px = (px + rng.int(3) - 1).clamp(0, 15),
                    1 => pz = (pz + rng.int(3) - 1).clamp(0, 15),
                    _ => py = (py + rng.int(3) - 1).clamp(4, 121),
                }
            }
        }
        // glowstone clusters hanging from the ceiling
        for _ in 0..3 {
            let gx = rng.int(16) as i32;
            let gz = rng.int(16) as i32;
            let mut gy: Option<i32> = None;
            for y in (88..121).rev() {
                if blocks[chunk_idx(gx as usize, y as usize, gz as usize)] == AIR
                    && blocks[chunk_idx(gx as usize, (y + 1) as usize, gz as usize)] == NETHERRACK
                {
                    gy = Some(y);
                    break;
                }
            }
            if let Some(y0) = gy {
                for dy in 0..=1i32 {
                    for dz in -1..=1i32 {
                        for dx in -1..=1i32 {
                            let x = gx + dx;
                            let z = gz + dz;
                            let y = y0 - dy;
                            if (0..16).contains(&x)
                                && (0..16).contains(&z)
                                && y > 5
                                && hash3(x0 + x, y, z0 + z, s.wrapping_add(9305)) % 4 != 0
                            {
                                let i = chunk_idx(x as usize, y as usize, z as usize);
                                if blocks[i] == AIR {
                                    blocks[i] = GLOWSTONE;
                                }
                            }
                        }
                    }
                }
            }
        }
        // nether brick fortresses in some region cells
        let rx0 = (x0 - 30).div_euclid(REGION);
        let rx1 = (x0 + CHUNK_SIZE as i32 + 30).div_euclid(REGION);
        let rz0 = (z0 - 30).div_euclid(REGION);
        let rz1 = (z0 + CHUNK_SIZE as i32 + 30).div_euclid(REGION);
        for rz in rz0..=rz1 {
            for rx in rx0..=rx1 {
                let hv = hash2(rx, rz, s.wrapping_add(9200));
                if hv % 3 != 1 {
                    continue;
                }
                let fwx = rx * REGION + 40 + (hv % 70) as i32;
                let fwz = rz * REGION + 40 + ((hv >> 8) % 70) as i32;
                let fy = 48 + ((hv >> 16) % 10) as i32;
                self.build_nether_fortress(blocks, cx, cz, fwx, fy, fwz);
            }
        }
        // player edits win over generation
        if let Some(map) = edits {
            for (&idx, &id) in map {
                if (idx as usize) < blocks.len() {
                    blocks[idx as usize] = id;
                }
            }
        }
        chunk.dirty = true;
        chunk
    }

    /// Nether brick fortress: 11x11 platform with pillars, crenellations and glowing lamps,
    /// plus a 3-wide bridge running along X with posts and side rails.
    fn build_nether_fortress(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, fy: i32, wz: i32) {
        // the fortress is carved into living rock: always overwrite
        let st = |blocks: &mut [u8], x: i32, y: i32, z: i32, id: u8, _force: bool| {
            self.stamp(blocks, cx, cz, x, y, z, id, true);
        };
        for dz in -5..=5 {
            for dx in -5..=5 {
                st(blocks, wx + dx, fy, wz + dz, NETHER_BRICK, false);
                if (dx.abs() == 5 || dz.abs() == 5) && (dx + dz).rem_euclid(2) == 0 {
                    st(blocks, wx + dx, fy + 1, wz + dz, NETHER_BRICK, false);
                }
            }
        }
        for &(dx, dz) in &[(-5i32, -5i32), (5, -5), (-5, 5), (5, 5)] {
            for dy in 1..=4 {
                st(blocks, wx + dx, fy + dy, wz + dz, NETHER_BRICK, false);
            }
            st(blocks, wx + dx, fy + 5, wz + dz, GLOWSTONE, false);
        }
        for x in -24..=24i32 {
            if x.abs() <= 5 {
                continue;
            }
            for dz in -1..=1 {
                st(blocks, wx + x, fy, wz + dz, NETHER_BRICK, false);
            }
            if x.rem_euclid(8) == 0 {
                for dy in -3..=-1 {
                    st(blocks, wx + x, fy + dy, wz - 1, NETHER_BRICK, false);
                    st(blocks, wx + x, fy + dy, wz + 1, NETHER_BRICK, false);
                }
                if x.rem_euclid(16) == 0 {
                    st(blocks, wx + x, fy + 1, wz - 2, NETHER_BRICK, false);
                    st(blocks, wx + x, fy + 2, wz - 2, GLOWSTONE, false);
                    st(blocks, wx + x, fy + 1, wz + 2, NETHER_BRICK, false);
                    st(blocks, wx + x, fy + 2, wz + 2, GLOWSTONE, false);
                }
            } else if x.rem_euclid(2) == 0 {
                st(blocks, wx + x, fy + 1, wz - 2, NETHER_BRICK, false);
                st(blocks, wx + x, fy + 1, wz + 2, NETHER_BRICK, false);
            }
        }
    }

    /// Deterministic crystal geode site for cell (gx, gz) of the 48-block grid.
    pub fn geode_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32, f32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(5000));
        if (hv >> 8) % 2 != 0 {
            return None;
        }
        let wx = gx * GEODE_CELL + 8 + (hv % 32) as i32;
        let wz = gz * GEODE_CELL + 8 + ((hv >> 4) % 32) as i32;
        let col = self.column_info(wx, wz);
        if col.height < 18 || matches!(col.biome, Biome::Ocean | Biome::Beach) {
            return None;
        }
        let cy = (8 + ((hv >> 12) % 29) as i32).min(col.height - 9).max(8);
        let r = 4.0 + ((hv >> 20) % 3) as f32;
        Some((wx, wz, cy, r))
    }

    fn place_geodes(&self, blocks: &mut [u8], cx: i32, cz: i32, x0: i32, z0: i32, s: u32) {
        let _ = (cx, cz, s);
        let gx0 = (x0 - 8).div_euclid(GEODE_CELL);
        let gx1 = (x0 + CHUNK_SIZE as i32 + 8).div_euclid(GEODE_CELL);
        let gz0 = (z0 - 8).div_euclid(GEODE_CELL);
        let gz1 = (z0 + CHUNK_SIZE as i32 + 8).div_euclid(GEODE_CELL);
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                let Some((wx, wz, cy, r)) = self.geode_site(gx, gz) else { continue };
                let rr = (r + 1.0).ceil() as i32;
                let x_start = (wx - rr).max(x0);
                let x_end = (wx + rr).min(x0 + CHUNK_SIZE as i32 - 1);
                let z_start = (wz - rr).max(z0);
                let z_end = (wz + rr).min(z0 + CHUNK_SIZE as i32 - 1);
                for y in (cy - rr).max(1)..=(cy + rr).min(124) {
                    for bz in z_start..=z_end {
                        for bx in x_start..=x_end {
                            let dx = (bx - wx) as f32;
                            let dy = (y - cy) as f32;
                            let dz = (bz - wz) as f32;
                            let d = (dx * dx + dy * dy + dz * dz).sqrt();
                            if d > r + 0.45 {
                                continue;
                            }
                            let lx = (bx - x0) as usize;
                            let lz = (bz - z0) as usize;
                            let i = chunk_idx(lx, y as usize, lz);
                            if blocks[i] != STONE {
                                continue;
                            }
                            blocks[i] = if d >= r - 0.7 {
                                GEODE_SHELL
                            } else if d >= r - 2.1 {
                                AMETHYST_BLOCK
                            } else {
                                AIR
                            };
                        }
                    }
                }
            }
        }
    }

    /// Deterministic vertical ore shaft site for cell (gx, gz) of the 96-block grid.
    pub fn shaft_site(&self, gx: i32, gz: i32) -> Option<(i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(5100));
        if (hv >> 8) % 10 >= 4 {
            return None;
        }
        let wx = gx * SHAFT_CELL + 12 + (hv % 72) as i32;
        let wz = gz * SHAFT_CELL + 12 + ((hv >> 4) % 72) as i32;
        let c = self.column_info(wx, wz);
        if c.height <= SEA_LEVEL + 6 || c.height > WORLD_HEIGHT as i32 - 8 || matches!(c.biome, Biome::Ocean | Biome::Beach) {
            return None;
        }
        Some((wx, wz))
    }

    fn place_vertical_shafts(&self, blocks: &mut [u8], cx: i32, cz: i32, x0: i32, z0: i32, s: u32) {
        let _ = (cx, cz);
        let gx0 = (x0 - 2).div_euclid(SHAFT_CELL);
        let gx1 = (x0 + CHUNK_SIZE as i32 + 2).div_euclid(SHAFT_CELL);
        let gz0 = (z0 - 2).div_euclid(SHAFT_CELL);
        let gz1 = (z0 + CHUNK_SIZE as i32 + 2).div_euclid(SHAFT_CELL);
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                let Some((wx, wz)) = self.shaft_site(gx, gz) else { continue };
                let col = self.column_info(wx, wz);
                let top = col.height - 3;
                let bottom = 12i32;
                if top <= bottom + 4 {
                    continue;
                }
                for y in bottom..=top {
                    for dz in -1..=1i32 {
                        for dx in -1..=1i32 {
                            let bx = wx + dx;
                            let bz = wz + dz;
                            if bx < x0 || bx >= x0 + CHUNK_SIZE as i32 || bz < z0 || bz >= z0 + CHUNK_SIZE as i32 {
                                continue;
                            }
                            let i = chunk_idx((bx - x0) as usize, y as usize, (bz - z0) as usize);
                            let cur = blocks[i];
                            if cur == BEDROCK || is_liquid(cur) || cur == AIR {
                                continue;
                            }
                            if matches!(
                                cur,
                                STONE | DIRT | GRAVEL | SAND | SANDSTONE | PODZOL | GRASS | MUD | COAL_ORE | IRON_ORE | GOLD_ORE | DIAMOND_ORE | REDSTONE_ORE
                            ) {
                                blocks[i] = AIR;
                            }
                        }
                    }
                    // ore specks on the ring surrounding the tube, weighted by depth
                    for dz in -2..=2i32 {
                        for dx in -2..=2i32 {
                            if dx.abs() != 2 && dz.abs() != 2 {
                                continue;
                            }
                            let bx = wx + dx;
                            let bz = wz + dz;
                            if bx < x0 || bx >= x0 + CHUNK_SIZE as i32 || bz < z0 || bz >= z0 + CHUNK_SIZE as i32 {
                                continue;
                            }
                            let h = hash3(bx, y, bz, s.wrapping_add(5300));
                            if h % 100 >= 14 {
                                continue;
                            }
                            let ore = if y <= 16 && h % 29 == 0 {
                                DIAMOND_ORE
                            } else if y <= 26 && h % 11 < 3 {
                                GOLD_ORE
                            } else if y <= 46 && h % 3 == 0 {
                                IRON_ORE
                            } else if h % 2 == 0 {
                                COAL_ORE
                            } else {
                                0
                            };
                            if ore == 0 {
                                continue;
                            }
                            let i = chunk_idx((bx - x0) as usize, y as usize, (bz - z0) as usize);
                            if blocks[i] == STONE {
                                blocks[i] = ore;
                            }
                        }
                    }
                }
            }
        }
    }

    fn place_underground_lakes(&self, blocks: &mut [u8], cx: i32, cz: i32, x0: i32, z0: i32, s: u32) {
        let _ = (cx, cz);
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let wx = x0 + lx as i32;
                let wz = z0 + lz as i32;
                let col = self.column_info(wx, wz);
                if col.height <= SEA_LEVEL + 4 || matches!(col.biome, Biome::Ocean | Biome::Beach) {
                    continue;
                }
                let ln = perlin2(wx as f32 * 0.032, wz as f32 * 0.032, s.wrapping_add(5200))
                    + perlin2(wx as f32 * 0.09, wz as f32 * 0.09, s.wrapping_add(5201)) * 0.35;
                if ln <= 0.55 {
                    continue;
                }
                let wl = 10 + (hash2(wx, wz, s.wrapping_add(5202)) % 5) as i32;
                for y in 6..=wl {
                    let i = chunk_idx(lx, y as usize, lz);
                    if blocks[i] == AIR {
                        blocks[i] = WATER;
                    }
                }
            }
        }
    }

    /// Deterministic lava fall site for cell (gx, gz) of the 40-block grid.
    pub fn lava_fall_site(&self, gx: i32, gz: i32) -> Option<(i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(5400));
        if (hv >> 8) % 4 != 0 {
            return None;
        }
        let wx = gx * LAVA_FALL_CELL + 6 + (hv % 28) as i32;
        let wz = gz * LAVA_FALL_CELL + 6 + ((hv >> 4) % 28) as i32;
        let c = self.column_info(wx, wz);
        if c.height <= SEA_LEVEL + 6 || matches!(c.biome, Biome::Ocean | Biome::Beach) {
            return None;
        }
        Some((wx, wz))
    }

    fn place_lava_falls(&self, blocks: &mut [u8], cx: i32, cz: i32, x0: i32, z0: i32, s: u32) {
        let _ = (cx, cz, s);
        let gx0 = x0.div_euclid(LAVA_FALL_CELL);
        let gx1 = (x0 + CHUNK_SIZE as i32 - 1).div_euclid(LAVA_FALL_CELL);
        let gz0 = z0.div_euclid(LAVA_FALL_CELL);
        let gz1 = (z0 + CHUNK_SIZE as i32 - 1).div_euclid(LAVA_FALL_CELL);
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                let Some((wx, wz)) = self.lava_fall_site(gx, gz) else { continue };
                if wx < x0 || wx >= x0 + CHUNK_SIZE as i32 || wz < z0 || wz >= z0 + CHUNK_SIZE as i32 {
                    continue;
                }
                let col = self.column_info(wx, wz);
                let lx = (wx - x0) as usize;
                let lz = (wz - z0) as usize;
                let top_scan = (col.height - 6).clamp(20, 60);
                let mut start: Option<i32> = None;
                for y in (12..=top_scan).rev() {
                    let i = chunk_idx(lx, y as usize, lz);
                    let above = chunk_idx(lx, (y + 1) as usize, lz);
                    if blocks[i] == AIR && is_solid(blocks[above]) && !is_liquid(blocks[above]) {
                        start = Some(y);
                        break;
                    }
                }
                let Some(y0) = start else { continue };
                let mut placed = 0;
                for y in (7..=y0).rev() {
                    let i = chunk_idx(lx, y as usize, lz);
                    if blocks[i] == AIR {
                        blocks[i] = if y == y0 { LAVA } else { LAVA_FALLING };
                        placed += 1;
                    } else if placed > 0 {
                        break;
                    }
                    if placed > 22 {
                        break;
                    }
                }
            }
        }
    }

    /// Giant red/brown mushrooms scattered through the dark forest.
    fn place_dark_mushrooms(&self, blocks: &mut [u8], cx: i32, cz: i32, x0: i32, z0: i32) {
        let s = self.seed;
        let cell = 7i32;
        let gx0 = (x0 - 4).div_euclid(cell);
        let gx1 = (x0 + CHUNK_SIZE as i32 + 4).div_euclid(cell);
        let gz0 = (z0 - 4).div_euclid(cell);
        let gz1 = (z0 + CHUNK_SIZE as i32 + 4).div_euclid(cell);
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                let hv = hash2(gx, gz, s.wrapping_add(1400));
                let wx0 = gx * cell + (hv % 5) as i32;
                let wz0 = gz * cell + ((hv >> 4) % 5) as i32;
                let bchk = self.column_info(wx0, wz0).biome;
                let dens = if bchk == Biome::MushroomFields { 0.55 } else { 0.28 };
                if frand(hv >> 9) >= dens {
                    continue;
                }
                let wx = gx * cell + (hv % 5) as i32;
                let wz = gz * cell + ((hv >> 4) % 5) as i32;
                let col = self.column_info(wx, wz);
                if !matches!(col.biome, Biome::DarkForest | Biome::MushroomFields) || col.height <= SEA_LEVEL + 1 || col.height > WORLD_HEIGHT as i32 - 14 {
                    continue;
                }
                let h = col.height;
                let stem_h = 4 + ((hv >> 12) % 3) as i32;
                for y in 1..=stem_h {
                    self.stamp(blocks, cx, cz, wx, h + y, wz, MUSHROOM_STEM, true);
                }
                let cap = if hv & 1 == 0 { MUSHROOM_CAP_RED } else { MUSHROOM_CAP_BROWN };
                let t = h + stem_h;
                for dz in -2..=2i32 {
                    for dx in -2..=2i32 {
                        let d2 = dx * dx + dz * dz;
                        if d2 > 5 {
                            continue;
                        }
                        self.stamp(blocks, cx, cz, wx + dx, t + 1, wz + dz, cap, false);
                        if dx.abs() <= 1 && dz.abs() <= 1 {
                            self.stamp(blocks, cx, cz, wx + dx, t + 2, wz + dz, cap, false);
                        }
                        if d2 == 5 {
                            self.stamp(blocks, cx, cz, wx + dx, t, wz + dz, cap, false);
                        }
                    }
                }
            }
        }
    }

    /// Deterministic swamp hut site for cell (gx, gz) of the 80-block grid.
    pub fn swamp_hut_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(1500));
        if (hv >> 8) % 3 != 0 {
            return None;
        }
        let wx = gx * SWAMP_HUT_CELL + 20 + (hv % 40) as i32;
        let wz = gz * SWAMP_HUT_CELL + 20 + ((hv >> 4) % 40) as i32;
        let col = self.column_info(wx, wz);
        if col.biome != Biome::Swamp || col.height <= SEA_LEVEL + 1 {
            return None;
        }
        for (dx, dz) in [(6, 0), (-6, 0), (0, 6), (0, -6)] {
            if self.column_info(wx + dx, wz + dz).biome != Biome::Swamp {
                return None;
            }
        }
        Some((wx, wz, col.height))
    }

    /// Deterministic woodland mansion site for cell (gx, gz) of the 256-block grid.
    pub fn mansion_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(1600));
        if (hv >> 8) % 2 != 0 {
            return None;
        }
        let wx = gx * MANSION_CELL + 50 + (hv % 140) as i32;
        let wz = gz * MANSION_CELL + 50 + ((hv >> 4) % 140) as i32;
        let center = self.column_info(wx, wz);
        if center.biome != Biome::DarkForest || center.height <= SEA_LEVEL + 1 || center.height > WORLD_HEIGHT as i32 - 26 {
            return None;
        }
        let mut min_h = center.height;
        let mut max_h = center.height;
        let mut dark = 0;
        for &(dx, dz) in &[(9, 0), (-9, 0), (0, 7), (0, -7), (8, 6), (-8, -6)] {
            let c = self.column_info(wx + dx, wz + dz);
            if c.biome == Biome::DarkForest {
                dark += 1;
            }
            if c.height <= SEA_LEVEL + 1 {
                return None;
            }
            min_h = min_h.min(c.height);
            max_h = max_h.max(c.height);
        }
        if dark < 4 || max_h - min_h > 10 {
            return None;
        }
        Some((wx, wz, center.height))
    }

    /// Deterministic ruin site for cell (gx, gz) of the 64-block grid (~30% of cells).
    pub fn ruin_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(1700));
        if (hv >> 8) % 10 >= 3 {
            return None;
        }
        let wx = gx * RUIN_CELL + 12 + (hv % 36) as i32;
        let wz = gz * RUIN_CELL + 12 + ((hv >> 4) % 36) as i32;
        let c = self.column_info(wx, wz);
        if !matches!(c.biome, Biome::Plains | Biome::Forest | Biome::DarkForest | Biome::BambooJungle | Biome::Savanna)
            || c.height <= SEA_LEVEL + 1
            || c.height > WORLD_HEIGHT as i32 - 12
        {
            return None;
        }
        Some((wx, wz, c.height))
    }

    fn place_new_structures(&self, blocks: &mut [u8], cx: i32, cz: i32, x0: i32, z0: i32) {
        let x1 = x0 + CHUNK_SIZE as i32;
        let z1 = z0 + CHUNK_SIZE as i32;
        let (gx0, gx1) = ((x0 - 8).div_euclid(SWAMP_HUT_CELL), (x1 + 8).div_euclid(SWAMP_HUT_CELL));
        let (gz0, gz1) = ((z0 - 8).div_euclid(SWAMP_HUT_CELL), (z1 + 8).div_euclid(SWAMP_HUT_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.swamp_hut_site(gx, gz) {
                    self.build_swamp_hut(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        let (gx0, gx1) = ((x0 - 16).div_euclid(MANSION_CELL), (x1 + 16).div_euclid(MANSION_CELL));
        let (gz0, gz1) = ((z0 - 14).div_euclid(MANSION_CELL), (z1 + 14).div_euclid(MANSION_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.mansion_site(gx, gz) {
                    self.build_mansion(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        let (gx0, gx1) = ((x0 - 6).div_euclid(RUIN_CELL), (x1 + 6).div_euclid(RUIN_CELL));
        let (gz0, gz1) = ((z0 - 6).div_euclid(RUIN_CELL), (z1 + 6).div_euclid(RUIN_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.ruin_site(gx, gz) {
                    self.build_ruin(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // ruined nether portals (5x5 footprint: padding 5)
        let (gx0, gx1) = ((x0 - 5).div_euclid(RUINED_PORTAL_CELL), (x1 + 5).div_euclid(RUINED_PORTAL_CELL));
        let (gz0, gz1) = ((z0 - 5).div_euclid(RUINED_PORTAL_CELL), (z1 + 5).div_euclid(RUINED_PORTAL_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.ruined_portal_site(gx, gz) {
                    self.build_ruined_portal(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // underground catacombs (corridors reach ~14 blocks: padding 16)
        let (gx0, gx1) = ((x0 - 16).div_euclid(CATACOMB_CELL), (x1 + 16).div_euclid(CATACOMB_CELL));
        let (gz0, gz1) = ((z0 - 16).div_euclid(CATACOMB_CELL), (z1 + 16).div_euclid(CATACOMB_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, wy)) = self.catacomb_site(gx, gz) {
                    self.build_catacomb(blocks, cx, cz, wx, wz, wy);
                }
            }
        }
        // stilt villages on shallow water (9x9: padding 8)
        let (gx0, gx1) = ((x0 - 8).div_euclid(WATER_VILLAGE_CELL), (x1 + 8).div_euclid(WATER_VILLAGE_CELL));
        let (gz0, gz1) = ((z0 - 8).div_euclid(WATER_VILLAGE_CELL), (z1 + 8).div_euclid(WATER_VILLAGE_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, fy)) = self.water_village_site(gx, gz) {
                    self.build_water_village(blocks, cx, cz, wx, wz, fy);
                }
            }
        }
        // sunken cities on the deep ocean floor (15x15: padding 9)
        let (gx0, gx1) = ((x0 - 9).div_euclid(SUNKEN_CITY_CELL), (x1 + 9).div_euclid(SUNKEN_CITY_CELL));
        let (gz0, gz1) = ((z0 - 9).div_euclid(SUNKEN_CITY_CELL), (z1 + 9).div_euclid(SUNKEN_CITY_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.sunken_city_site(gx, gz) {
                    self.build_sunken_city(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // cherry shrines in cherry groves (7x7: padding 5)
        let (gx0, gx1) = ((x0 - 5).div_euclid(CHERRY_SHRINE_CELL), (x1 + 5).div_euclid(CHERRY_SHRINE_CELL));
        let (gz0, gz1) = ((z0 - 5).div_euclid(CHERRY_SHRINE_CELL), (z1 + 5).div_euclid(CHERRY_SHRINE_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.cherry_shrine_site(gx, gz) {
                    self.build_cherry_shrine(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // autumn cabins in autumn forests (7x5: padding 6)
        let (gx0, gx1) = ((x0 - 6).div_euclid(AUTUMN_CABIN_CELL), (x1 + 6).div_euclid(AUTUMN_CABIN_CELL));
        let (gz0, gz1) = ((z0 - 6).div_euclid(AUTUMN_CABIN_CELL), (z1 + 6).div_euclid(AUTUMN_CABIN_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.autumn_cabin_site(gx, gz) {
                    self.build_autumn_cabin(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // giant mushroom huts in mushroom fields (9x9: padding 6)
        let (gx0, gx1) = ((x0 - 6).div_euclid(MUSHROOM_HUT_CELL), (x1 + 6).div_euclid(MUSHROOM_HUT_CELL));
        let (gz0, gz1) = ((z0 - 6).div_euclid(MUSHROOM_HUT_CELL), (z1 + 6).div_euclid(MUSHROOM_HUT_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.mushroom_hut_site(gx, gz) {
                    self.build_mushroom_hut(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // bandit camps (14x14: padding 9)
        let (gx0, gx1) = ((x0 - 9).div_euclid(BANDIT_CAMP_CELL), (x1 + 9).div_euclid(BANDIT_CAMP_CELL));
        let (gz0, gz1) = ((z0 - 9).div_euclid(BANDIT_CAMP_CELL), (z1 + 9).div_euclid(BANDIT_CAMP_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.bandit_camp_site(gx, gz) {
                    self.build_bandit_camp(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // crystal shrines in crystal fields (7x7: padding 7)
        let (gx0, gx1) = ((x0 - 7).div_euclid(CRYSTAL_SHRINE_CELL), (x1 + 7).div_euclid(CRYSTAL_SHRINE_CELL));
        let (gz0, gz1) = ((z0 - 7).div_euclid(CRYSTAL_SHRINE_CELL), (z1 + 7).div_euclid(CRYSTAL_SHRINE_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.crystal_shrine_site(gx, gz) {
                    self.build_crystal_shrine(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // frozen chapels on glaciers (5x5: padding 6)
        let (gx0, gx1) = ((x0 - 6).div_euclid(GLACIER_CHAPEL_CELL), (x1 + 6).div_euclid(GLACIER_CHAPEL_CELL));
        let (gz0, gz1) = ((z0 - 6).div_euclid(GLACIER_CHAPEL_CELL), (z1 + 6).div_euclid(GLACIER_CHAPEL_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.glacier_chapel_site(gx, gz) {
                    self.build_glacier_chapel(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // standing stones on moors (11x11: padding 8)
        let (gx0, gx1) = ((x0 - 8).div_euclid(MOOR_STONES_CELL), (x1 + 8).div_euclid(MOOR_STONES_CELL));
        let (gz0, gz1) = ((z0 - 8).div_euclid(MOOR_STONES_CELL), (z1 + 8).div_euclid(MOOR_STONES_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.moor_stones_site(gx, gz) {
                    self.build_moor_stones(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // birch lodges in birch groves (7x5: padding 6)
        let (gx0, gx1) = ((x0 - 6).div_euclid(BIRCH_LODGE_CELL), (x1 + 6).div_euclid(BIRCH_LODGE_CELL));
        let (gz0, gz1) = ((z0 - 6).div_euclid(BIRCH_LODGE_CELL), (z1 + 6).div_euclid(BIRCH_LODGE_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.birch_lodge_site(gx, gz) {
                    self.build_birch_lodge(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // windmills on open temperate plains/meadows/moors (11x11 blades: padding 9)
        let (gx0, gx1) = ((x0 - 9).div_euclid(WINDMILL_CELL), (x1 + 9).div_euclid(WINDMILL_CELL));
        let (gz0, gz1) = ((z0 - 9).div_euclid(WINDMILL_CELL), (z1 + 9).div_euclid(WINDMILL_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.windmill_site(gx, gz) {
                    self.build_windmill(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // desert oases (13x13: padding 9)
        let (gx0, gx1) = ((x0 - 9).div_euclid(OASIS_CELL), (x1 + 9).div_euclid(OASIS_CELL));
        let (gz0, gz1) = ((z0 - 9).div_euclid(OASIS_CELL), (z1 + 9).div_euclid(OASIS_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.oasis_site(gx, gz) {
                    self.build_oasis(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // coastal lighthouses (tower 5x5, gallery 7x7: padding 7)
        let (gx0, gx1) = ((x0 - 7).div_euclid(LIGHTHOUSE_CELL), (x1 + 7).div_euclid(LIGHTHOUSE_CELL));
        let (gz0, gz1) = ((z0 - 7).div_euclid(LIGHTHOUSE_CELL), (z1 + 7).div_euclid(LIGHTHOUSE_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.lighthouse_site(gx, gz) {
                    self.build_lighthouse(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // fishing piers reaching from the shore into the sea (3x14: padding 12)
        let (gx0, gx1) = ((x0 - 12).div_euclid(PIER_CELL), (x1 + 12).div_euclid(PIER_CELL));
        let (gz0, gz1) = ((z0 - 12).div_euclid(PIER_CELL), (z1 + 12).div_euclid(PIER_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, di, gy)) = self.pier_site(gx, gz) {
                    self.build_pier(blocks, cx, cz, wx, wz, di, gy);
                }
            }
        }
        // trading posts (11x11: padding 7)
        let (gx0, gx1) = ((x0 - 7).div_euclid(TRADEPOST_CELL), (x1 + 7).div_euclid(TRADEPOST_CELL));
        let (gz0, gz1) = ((z0 - 7).div_euclid(TRADEPOST_CELL), (z1 + 7).div_euclid(TRADEPOST_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.tradepost_site(gx, gz) {
                    self.build_tradepost(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // hermit huts (7x7: padding 5)
        let (gx0, gx1) = ((x0 - 5).div_euclid(HERMIT_CELL), (x1 + 5).div_euclid(HERMIT_CELL));
        let (gz0, gz1) = ((z0 - 5).div_euclid(HERMIT_CELL), (z1 + 5).div_euclid(HERMIT_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.hermit_site(gx, gz) {
                    self.build_hermit(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // crystal vaults underground (13x13: padding 8)
        let (gx0, gx1) = ((x0 - 8).div_euclid(VAULT_CELL), (x1 + 8).div_euclid(VAULT_CELL));
        let (gz0, gz1) = ((z0 - 8).div_euclid(VAULT_CELL), (z1 + 8).div_euclid(VAULT_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, wy)) = self.crystal_vault_site(gx, gz) {
                    self.build_crystal_vault(blocks, cx, cz, wx, wz, wy);
                }
            }
        }
        // deep forges underground (9x9: padding 6)
        let (gx0, gx1) = ((x0 - 6).div_euclid(DEEP_FORGE_CELL), (x1 + 6).div_euclid(DEEP_FORGE_CELL));
        let (gz0, gz1) = ((z0 - 6).div_euclid(DEEP_FORGE_CELL), (z1 + 6).div_euclid(DEEP_FORGE_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, wy)) = self.deep_forge_site(gx, gz) {
                    self.build_deep_forge(blocks, cx, cz, wx, wz, wy);
                }
            }
        }
        // colosseums with trial altars (15x15: padding 9)
        let (gx0, gx1) = ((x0 - 9).div_euclid(COLOSSEUM_CELL), (x1 + 9).div_euclid(COLOSSEUM_CELL));
        let (gz0, gz1) = ((z0 - 9).div_euclid(COLOSSEUM_CELL), (z1 + 9).div_euclid(COLOSSEUM_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.colosseum_site(gx, gz) {
                    self.build_colosseum(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // sunken ruins on the ocean floor (9x9: padding 7)
        let (gx0, gx1) = ((x0 - 7).div_euclid(RUINS_CELL), (x1 + 7).div_euclid(RUINS_CELL));
        let (gz0, gz1) = ((z0 - 7).div_euclid(RUINS_CELL), (z1 + 7).div_euclid(RUINS_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.ruins_site(gx, gz) {
                    self.build_ruins(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // obsidian forges in volcanic wastes (9x9: padding 7)
        let (gx0, gx1) = ((x0 - 7).div_euclid(FORGE_CELL), (x1 + 7).div_euclid(FORGE_CELL));
        let (gz0, gz1) = ((z0 - 7).div_euclid(FORGE_CELL), (z1 + 7).div_euclid(FORGE_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.forge_site(gx, gz) {
                    self.build_forge(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // nomad camps on the golden steppe (9x9: padding 7)
        let (gx0, gx1) = ((x0 - 7).div_euclid(CAMP_CELL), (x1 + 7).div_euclid(CAMP_CELL));
        let (gz0, gz1) = ((z0 - 7).div_euclid(CAMP_CELL), (z1 + 7).div_euclid(CAMP_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.camp_site(gx, gz) {
                    self.build_camp(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // ancient crypts (13x13: padding 8)
        let (gx0, gx1) = ((x0 - 8).div_euclid(CRYPT_CELL), (x1 + 8).div_euclid(CRYPT_CELL));
        let (gz0, gz1) = ((z0 - 8).div_euclid(CRYPT_CELL), (z1 + 8).div_euclid(CRYPT_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.crypt_site(gx, gz) {
                    self.build_crypt(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // trial arenas (17x17: padding 10)
        let (gx0, gx1) = ((x0 - 10).div_euclid(ARENA_CELL), (x1 + 10).div_euclid(ARENA_CELL));
        let (gz0, gz1) = ((z0 - 10).div_euclid(ARENA_CELL), (z1 + 10).div_euclid(ARENA_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz, gy)) = self.arena_site(gx, gz) {
                    self.build_arena(blocks, cx, cz, wx, wz, gy);
                }
            }
        }
        // natural rock arches (13 along the span, 3 deep: padding 8)
        let (gx0, gx1) = ((x0 - 8).div_euclid(ROCK_ARCH_CELL), (x1 + 8).div_euclid(ROCK_ARCH_CELL));
        let (gz0, gz1) = ((z0 - 8).div_euclid(ROCK_ARCH_CELL), (z1 + 8).div_euclid(ROCK_ARCH_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((ax, az, orient, _)) = self.rock_arch_site(gx, gz) {
                    self.build_rock_arch(blocks, cx, cz, ax, az, orient);
                }
            }
        }
        // ocean monuments (17x17 footprint: padding 9)
        let (gx0, gx1) = ((x0 - 9).div_euclid(MONUMENT_CELL), (x1 + 9).div_euclid(MONUMENT_CELL));
        let (gz0, gz1) = ((z0 - 9).div_euclid(MONUMENT_CELL), (z1 + 9).div_euclid(MONUMENT_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz)) = self.monument_site(gx, gz) {
                    self.build_monument(blocks, cx, cz, wx, wz);
                }
            }
        }
        // river bridges (span up to 13 blocks along X, 5 wide along Z: padding 15)
        let (gx0, gx1) = ((x0 - 15).div_euclid(BRIDGE_CELL), (x1 + 15).div_euclid(BRIDGE_CELL));
        let (gz0, gz1) = ((z0 - 5).div_euclid(BRIDGE_CELL), (z1 + 5).div_euclid(BRIDGE_CELL));
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, wz)) = self.bridge_site(gx, gz) {
                    if let Some((lx, rx, dy)) = self.bridge_span(wx, wz) {
                        self.build_bridge(blocks, cx, cz, wx, wz, lx, rx, dy);
                    }
                }
            }
        }
    }

    /// Ruined portal site: one cell in four on dry land.
    pub fn ruined_portal_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(12000));
        if (hv >> 24) % 4 != 0 { return None; }
        let wx = gx * RUINED_PORTAL_CELL + 24 + ((hv % 160) as i32);
        let wz = gz * RUINED_PORTAL_CELL + 24 + (((hv >> 8) % 160) as i32);
        let c = self.column_info(wx, wz);
        if matches!(c.biome, Biome::Ocean | Biome::FrozenOcean | Biome::Beach) || c.height <= SEA_LEVEL + 2 || c.height > WORLD_HEIGHT as i32 - 22 {
            return None;
        }
        let mut gy = c.height;
        for dz in -2..=2i32 { for dx in -2..=2i32 {
            let cc = self.column_info(wx + dx, wz + dz);
            if cc.height <= SEA_LEVEL + 1 || (cc.height - c.height).abs() > 5 || cc.ravine > 0.2 { return None; }
            gy = gy.max(cc.height);
        }}
        Some((wx, wz, gy))
    }

    fn build_ruined_portal(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, gy: i32) {
        let s = self.seed.wrapping_add(12010);
        let hv = hash2(wx, wz, s);
        // low ruined platform
        for dz in -2..=2i32 { for dx in -2..=2i32 {
            self.stamp(blocks, cx, cz, wx + dx, gy, wz + dz, if hash3(wx + dx, gy, wz + dz, s) % 5 == 0 { OBSIDIAN } else { NETHERRACK }, true);
        }}
        // 4x5 obsidian frame along X at z=wz with random holes
        for iy in 0..5i32 {
            for ix in 0..4i32 {
                let edge = iy == 0 || iy == 4 || ix == 0 || ix == 3;
                if !edge { continue; }
                if hash3(wx + ix, gy + iy, wz, s.wrapping_add(1)) % 10 < 3 { continue; }
                self.stamp(blocks, cx, cz, wx - 2 + ix, gy + 1 + iy, wz, OBSIDIAN, true);
            }
        }
        if hv & 1 == 0 { self.stamp(blocks, cx, cz, wx - 1, gy + 1, wz, GOLD_BLOCK, true); }
        if hv & 2 == 0 { self.stamp(blocks, cx, cz, wx, gy + 1, wz, CHEST, true); }
        for _ in 0..6 {
            let dx = (hash3(wx, gy, wz, s.wrapping_add(2)) % 5) as i32 - 2;
            let dz = (hash3(wz, gy, wx, s.wrapping_add(3)) % 5) as i32 - 2;
            self.stamp(blocks, cx, cz, wx + dx, gy + 1, wz + dz, NETHERRACK, false);
        }
        self.stamp(blocks, cx, cz, wx + 2, gy + 1, wz + 1, TORCH, true);
    }

    /// Underground catacomb site: a brick complex below the surface.
    pub fn catacomb_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(13000));
        if (hv >> 24) % 4 != 0 { return None; }
        let wx = gx * CATACOMB_CELL + 24 + ((hv % 72) as i32);
        let wz = gz * CATACOMB_CELL + 24 + (((hv >> 8) % 72) as i32);
        let wy = 20 + ((hv >> 16) % 12) as i32;
        let c = self.column_info(wx, wz);
        if matches!(c.biome, Biome::Ocean | Biome::FrozenOcean | Biome::Beach) || c.height < wy + 18 || c.height > WORLD_HEIGHT as i32 - 10 {
            return None;
        }
        for (dx, dz) in [(-12, 0), (12, 0), (0, -12), (0, 12), (-8, -8), (8, 8)] {
            let cc = self.column_info(wx + dx, wz + dz);
            if matches!(cc.biome, Biome::Ocean | Biome::FrozenOcean | Biome::Beach) || cc.height < wy + 12 || cc.height > WORLD_HEIGHT as i32 - 10 {
                return None;
            }
        }
        Some((wx, wz, wy))
    }

    fn build_catacomb(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, wy: i32) {
        let s = self.seed.wrapping_add(13010);
        let brick = |x: i32, y: i32, z: i32| -> u8 {
            if hash3(x, y, z, s) % 100 < 34 { MOSSY_COBBLE } else { STONE_BRICKS }
        };
        // 9x9 room, 4 high interior
        for dz in -5..=5i32 { for dx in -5..=5i32 {
            let edge = dx.abs() == 5 || dz.abs() == 5;
            self.stamp(blocks, cx, cz, wx + dx, wy - 1, wz + dz, if edge { brick(wx+dx,wy-1,wz+dz) } else { STONE_BRICKS }, true);
            for y in wy..=(wy + 4) {
                let id = if edge { brick(wx+dx,y,wz+dz) } else if y == wy + 4 { brick(wx+dx,y,wz+dz) } else { AIR };
                self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, id, true);
            }
        }}
        // 4 interior pillars
        for &(px, pz) in &[(-2i32, -2i32), (2, -2), (-2, 2), (2, 2)] {
            for y in wy..=(wy + 4) {
                self.stamp(blocks, cx, cz, wx + px, y, wz + pz, brick(wx + px, y, wz + pz), true);
            }
        }
        // corridors N/S/E/W, 3 wide, length 9
        let dirs: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
        for (di, &(dx, dz)) in dirs.iter().enumerate() {
            if (hash3(wx, wy, wz, s.wrapping_add(di as u32)) & 1) == 1 { continue; }
            for step in 5..=14i32 {
                for side in -1..=1i32 {
                    let (x, z) = if dx != 0 { (wx + dx * step, wz + side) } else { (wx + side, wz + dz * step) };
                    for y in wy..=(wy + 3) {
                        let id = if y == wy + 3 || side != 0 {
                            brick(x, y, z)
                        } else if y == wy && (step % 2 == 0) {
                            RAILS
                        } else {
                            AIR
                        };
                        self.stamp(blocks, cx, cz, x, y, z, id, true);
                    }
                    self.stamp(blocks, cx, cz, x, wy - 1, z, brick(x, wy - 1, z), true);
                }
            }
        }
        // spawner, chests and torches
        self.stamp(blocks, cx, cz, wx, wy, wz, SPAWNER, true);
        self.stamp(blocks, cx, cz, wx - 3, wy, wz + 3, CHEST, true);
        if (hash2(wx, wz, s) & 1) == 0 { self.stamp(blocks, cx, cz, wx + 3, wy, wz - 3, CHEST, true); }
        for &(tx, tz) in &[(-4i32, 0i32), (4, 0), (0, -4), (0, 4)] {
            self.stamp(blocks, cx, cz, wx + tx, wy + 2, wz + tz, TORCH, true);
        }
    }

    /// Stilt village site on shallow ocean water.
    pub fn water_village_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(14000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * WATER_VILLAGE_CELL + 20 + ((hv % 96) as i32);
        let wz = gz * WATER_VILLAGE_CELL + 20 + (((hv >> 8) % 96) as i32);
        let mut sea_cols = 0;
        let mut min_h = i32::MAX;
        let mut max_h = i32::MIN;
        for dz in -5..=5i32 { for dx in -5..=5i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if c.biome == Biome::Ocean || c.biome == Biome::Beach { sea_cols += 1; }
            min_h = min_h.min(c.height);
            max_h = max_h.max(c.height);
        }}
        if sea_cols == 0 && max_h >= SEA_LEVEL { return None; }
        if max_h >= SEA_LEVEL || min_h < SEA_LEVEL - 11 { return None; }
        if max_h - min_h > 7 { return None; }
        if self.near_monument(wx, wz, 6) { return None; }
        Some((wx, wz, SEA_LEVEL + 1))
    }

    fn build_water_village(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, fy: i32) {
        let s = self.seed.wrapping_add(14010);
        // platform 11x11 planks
        for dz in -5..=5i32 { for dx in -5..=5i32 {
            self.stamp(blocks, cx, cz, wx + dx, fy, wz + dz, OAK_PLANKS, true);
            self.stamp(blocks, cx, cz, wx + dx, fy + 1, wz + dz, AIR, true);
            self.stamp(blocks, cx, cz, wx + dx, fy + 2, wz + dz, AIR, true);
            self.stamp(blocks, cx, cz, wx + dx, fy + 3, wz + dz, AIR, true);
        }}
        // stilts under the platform edges
        for dz in -5..=5i32 { for dx in -5..=5i32 {
            if dx.abs() == 5 || dz.abs() == 5 {
                if (dx + dz).rem_euclid(3) != 0 { continue; }
                let g = self.column_info(wx + dx, wz + dz).height;
                for y in (g + 1)..fy {
                    self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, OAK_LOG, true);
                }
            }
        }}
        // three small huts
        let huts = [(0i32, 0i32), (-4, 4), (4, -6)];
        for (hi, &(ox, oz)) in huts.iter().enumerate() {
            let hx = wx + ox;
            let hz = wz + oz;
            if hx < wx - 5 || hx > wx + 5 || hz < wz - 5 || hz > wz + 5 { continue; }
            for dz in 0..=4i32 { for dx in 0..=4i32 {
                let edge = dx == 0 || dx == 4 || dz == 0 || dz == 4;
                let corner = (dx == 0 || dx == 4) && (dz == 0 || dz == 4);
                let door = dx == 0 && dz == 2;
                for ly in 1..=2i32 {
                    let id = if !edge || door { AIR } else if corner { OAK_LOG } else { OAK_PLANKS };
                    self.stamp(blocks, cx, cz, hx + dx, fy + ly, hz + dz, id, true);
                }
                if edge { self.stamp(blocks, cx, cz, hx + dx, fy + 3, hz + dz, BRICKS, true); }
            }}
            self.stamp(blocks, cx, cz, hx + 3, fy + 1, hz + 3, if hi == 0 { CHEST } else { CRAFTING_TABLE }, true);
            self.stamp(blocks, cx, cz, hx + 2, fy + 2, hz + 1, TORCH, true);
        }
        let _ = (s, hash2(wx, wz, s));
    }

    /// Sunken city site on the deep ocean floor.
    pub fn sunken_city_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(15000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * SUNKEN_CITY_CELL + 40 + ((hv % 160) as i32);
        let wz = gz * SUNKEN_CITY_CELL + 40 + (((hv >> 8) % 160) as i32);
        let c = self.column_info(wx, wz);
        if c.biome != Biome::Ocean || c.height > SEA_LEVEL - 8 { return None; }
        let mut max_h = c.height;
        for dz in -7..=7i32 { for dx in -7..=7i32 {
            let cc = self.column_info(wx + dx, wz + dz);
            if cc.biome != Biome::Ocean { return None; }
            max_h = max_h.max(cc.height);
        }}
        if max_h > SEA_LEVEL - 6 { return None; }
        if self.near_monument(wx, wz, 7) { return None; }
        Some((wx, wz, max_h + 1))
    }

    fn build_sunken_city(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, gy: i32) {
        let s = self.seed.wrapping_add(15010);
        let brick = |x: i32, y: i32, z: i32| -> u8 {
            if hash3(x, y, z, s) % 100 < 40 { MOSSY_COBBLE } else { STONE_BRICKS }
        };
        // ruined floor 13x13
        for dz in -6..=6i32 { for dx in -6..=6i32 {
            if (dx + dz).rem_euclid(5) != 0 {
                self.stamp(blocks, cx, cz, wx + dx, gy, wz + dz, brick(wx + dx, gy, wz + dz), true);
            }
        }}
        // perimeter walls 2-5 high with gaps
        for dz in -6..=6i32 { for dx in -6..=6i32 {
            if dx.abs() != 6 && dz.abs() != 6 { continue; }
            let h = 2 + (hash3(wx + dx, gy, wz + dz, s.wrapping_add(1)) % 4) as i32;
            for y in (gy + 1)..=(gy + h) {
                if hash3(wx + dx, y, wz + dz, s.wrapping_add(2)) % 7 == 0 { continue; }
                self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, brick(wx + dx, y, wz + dz), true);
            }
        }}
        // four tall columns with sea lanterns on top
        for &(dx, dz) in &[(-4i32, -4i32), (4, -4), (-4, 4), (4, 4)] {
            for y in (gy + 1)..=(gy + 6) {
                self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, brick(wx + dx, y, wz + dz), true);
            }
            self.stamp(blocks, cx, cz, wx + dx, gy + 7, wz + dz, SEA_LANTERN, true);
        }
        // central altar with chests
        self.stamp(blocks, cx, cz, wx, gy + 1, wz, GOLD_BLOCK, true);
        self.stamp(blocks, cx, cz, wx - 1, gy + 1, wz, CHEST, true);
        self.stamp(blocks, cx, cz, wx + 1, gy + 1, wz, CHEST, true);
    }

    /// Deterministic natural rock arch site for cell (gx, gz) of the 160-block grid: one cell in
    /// three on suitable dry terrain. Returns (center x, center z, orientation 0=X/1=Z, hash).
    pub fn rock_arch_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, u8, u32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(9100));
        if (hv >> 20) % 3 != 0 {
            return None;
        }
        let wx = gx * ROCK_ARCH_CELL + 24 + (hv % 112) as i32;
        let wz = gz * ROCK_ARCH_CELL + 24 + ((hv >> 8) % 112) as i32;
        let orient = ((hv >> 16) & 1) as u8;
        let center = self.column_info(wx, wz);
        if !matches!(
            center.biome,
            Biome::Mountains | Biome::Plains | Biome::Savanna | Biome::Desert | Biome::Badlands | Biome::Snowy | Biome::Taiga | Biome::Forest
        ) || center.height <= SEA_LEVEL + 3
            || center.height > WORLD_HEIGHT as i32 - 26
        {
            return None;
        }
        for step in -7..=7i32 {
            for d in -1..=1i32 {
                let (x, z) = if orient == 0 { (wx + step, wz + d) } else { (wx + d, wz + step) };
                let c = self.column_info(x, z);
                if c.height <= SEA_LEVEL + 2 || c.height > WORLD_HEIGHT as i32 - 22 || (c.height - center.height).abs() > 6 {
                    return None;
                }
                if matches!(c.biome, Biome::Ocean | Biome::Beach | Biome::Swamp) || c.canyon > 0.4 || c.ravine > 0.2 {
                    return None;
                }
            }
        }
        Some((wx, wz, orient, hv))
    }

    /// Builds a two-legged natural rock arch (span 13, rise 5, 3 thick) over the terrain.
    fn build_rock_arch(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, orient: u8) {
        let s = self.seed;
        let center_biome = self.column_info(wx, wz).biome;
        let (primary, accent, cap): (u8, u8, u8) = match center_biome {
            Biome::Desert => (SANDSTONE, SAND, SANDSTONE),
            Biome::Badlands => (SANDSTONE, TERRA_ORANGE, TERRA_RED),
            Biome::Snowy | Biome::Taiga => (STONE, COBBLE, SNOW),
            Biome::Mountains => (STONE, COBBLE, SNOW),
            _ => (STONE, MOSSY_COBBLE, COBBLE),
        };
        let mut gy = SEA_LEVEL;
        for step in -7..=7i32 {
            for d in -2..=2i32 {
                let (x, z) = if orient == 0 { (wx + step, wz + d) } else { (wx + d, wz + step) };
                gy = gy.max(self.column_info(x, z).height);
            }
        }
        let mat = |y: i32, x: i32, z: i32| -> u8 {
            let h = hash3(x, y, z, s.wrapping_add(9110)) % 10;
            if h < 7 { primary } else if h < 9 { accent } else { cap }
        };
        for step in -6..=6i32 {
            let t = step as f32 / 6.0;
            let rise = ((1.0 - t * t).max(0.0).sqrt() * 5.0).round() as i32;
            let top = gy + 7 + rise;
            for d in -1..=1i32 {
                let (x, z) = if orient == 0 { (wx + step, wz + d) } else { (wx + d, wz + step) };
                let g = self.column_info(x, z).height;
                let (from, to) = if step.abs() >= 4 {
                    ((g + 1).max(SEA_LEVEL + 1), top)
                } else {
                    (top - 2, top)
                };
                for y in from..=to {
                    if y > 1 && y < WORLD_HEIGHT as i32 {
                        self.stamp(blocks, cx, cz, x, y, z, mat(y, x, z), true);
                    }
                }
            }
        }
    }

    /// True when (wx, wz) is within `clearance` blocks of any ocean monument footprint (the
    /// monument spans radius 8 around its center); ocean structures use this to avoid
    /// generating on top of a monument.
    /// True when (wx, wz) is within `clearance` blocks of any village center.
    fn near_village(&self, wx: i32, wz: i32, clearance: i32) -> bool {
        let rx0 = (wx - clearance).div_euclid(REGION);
        let rx1 = (wx + clearance).div_euclid(REGION);
        let rz0 = (wz - clearance).div_euclid(REGION);
        let rz1 = (wz + clearance).div_euclid(REGION);
        for rz in rz0..=rz1 {
            for rx in rx0..=rx1 {
                if let Some((vx, vz, _)) = self.village_site(rx, rz) {
                    if (vx - wx).abs() <= clearance && (vz - wz).abs() <= clearance {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn near_monument(&self, wx: i32, wz: i32, clearance: i32) -> bool {
        let r = clearance + 8;
        let gx0 = (wx - r).div_euclid(MONUMENT_CELL);
        let gx1 = (wx + r).div_euclid(MONUMENT_CELL);
        let gz0 = (wz - r).div_euclid(MONUMENT_CELL);
        let gz1 = (wz + r).div_euclid(MONUMENT_CELL);
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((mx, mz)) = self.monument_site(gx, gz) {
                    if (mx - wx).abs() <= r && (mz - wz).abs() <= r {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Deterministic ocean monument site for cell (gx, gz) of the 448-block grid: half the cells
    /// whose 17x17 footprint is open ocean with a fairly even seabed. Returns (center x, center z).
    pub fn monument_site(&self, gx: i32, gz: i32) -> Option<(i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(7700));
        if hv % 2 != 0 {
            return None;
        }
        let wx = gx * MONUMENT_CELL + 64 + ((hv >> 4) % 320) as i32;
        let wz = gz * MONUMENT_CELL + 64 + ((hv >> 14) % 320) as i32;
        let (mut max_h, mut min_h) = (i32::MIN, i32::MAX);
        for dz in -8..=8i32 {
            for dx in -8..=8i32 {
                let c = self.column_info(wx + dx, wz + dz);
                if c.biome != Biome::Ocean {
                    return None;
                }
                max_h = max_h.max(c.height);
                min_h = min_h.min(c.height);
            }
        }
        if max_h > SEA_LEVEL - 4 || max_h - min_h > 16 {
            return None;
        }
        Some((wx, wz))
    }

    /// Stepped prismarine monument with a lit treasure room and two chests. The whole structure
    /// uses a fixed underwater vertical layout (floor y=50 .. cap y=59) so it always stays below
    /// the sea surface, and the terrain inside its footprint is reshaped to fit.
    fn build_monument(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32) {
        let y_base = SEA_LEVEL - 10; // 50: treasure room floor
        let ty = SEA_LEVEL - 6; // 54: base tier top / room ceiling
        let tier_top = |m: i32| -> i32 {
            if m <= 1 {
                SEA_LEVEL - 1
            } else if m <= 3 {
                SEA_LEVEL - 2
            } else if m <= 5 {
                SEA_LEVEL - 4
            } else {
                ty
            }
        };
        for dz in -7..=7i32 {
            for dx in -7..=7i32 {
                let g = self.column_info(wx + dx, wz + dz).height;
                let m = dx.abs().max(dz.abs());
                let top = tier_top(m);
                let start = g.min(y_base) + 1;
                for y in start..=top {
                    let corner = (m == 1 || m == 3 || m == 5 || m == 7)
                        && dx.abs() == m
                        && dz.abs() == m
                        && y == top;
                    let id = if corner || (dx == 0 && dz == 0 && y == top) { SEA_LANTERN } else { PRISMARINE };
                    self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, id, true);
                }
                // water above the reshaped top (replaces any terrain that poked higher)
                for y in (top + 1)..=SEA_LEVEL {
                    self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, WATER, true);
                }
            }
        }
        // treasure room 11x11 inside the base tier, floor at y_base, ceiling at ty
        for dz in -5..=5i32 {
            for dx in -5..=5i32 {
                for y in (y_base + 1)..ty {
                    self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, AIR, true);
                }
            }
        }
        // door openings on all four sides
        for k in -1..=1i32 {
            for y in (y_base + 1)..=(y_base + 2) {
                self.stamp(blocks, cx, cz, wx + 6, y, wz + k, AIR, true);
                self.stamp(blocks, cx, cz, wx + 7, y, wz + k, AIR, true);
                self.stamp(blocks, cx, cz, wx - 6, y, wz + k, AIR, true);
                self.stamp(blocks, cx, cz, wx - 7, y, wz + k, AIR, true);
                self.stamp(blocks, cx, cz, wx + k, y, wz + 6, AIR, true);
                self.stamp(blocks, cx, cz, wx + k, y, wz + 7, AIR, true);
                self.stamp(blocks, cx, cz, wx + k, y, wz - 6, AIR, true);
                self.stamp(blocks, cx, cz, wx + k, y, wz - 7, AIR, true);
            }
        }
        // treasure: gold centerpiece on the floor, two chests in opposite corners
        self.stamp(blocks, cx, cz, wx, y_base, wz, GOLD_BLOCK, true);
        self.stamp(blocks, cx, cz, wx - 3, y_base + 1, wz - 3, CHEST, true);
        self.stamp(blocks, cx, cz, wx + 3, y_base + 1, wz + 3, CHEST, true);
    }

    /// Deterministic river bridge site for cell (gx, gz) of the 96-block grid.
    pub fn bridge_site(&self, gx: i32, gz: i32) -> Option<(i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(8800));
        if hv % 5 != 0 {
            return None;
        }
        let wx = gx * BRIDGE_CELL + 16 + ((hv >> 4) % 64) as i32;
        let wz = gz * BRIDGE_CELL + 16 + ((hv >> 14) % 64) as i32;
        self.bridge_span(wx, wz)?;
        Some((wx, wz))
    }

    /// Bridge span details for a river center: dry bank x coordinates on both sides along X and
    /// the deck height (top of the highest bank, at least SEA_LEVEL+1).
    pub fn bridge_span(&self, wx: i32, wz: i32) -> Option<(i32, i32, i32)> {
        let c = self.column_info(wx, wz);
        if c.height > SEA_LEVEL || c.biome == Biome::Ocean || c.biome == Biome::Beach {
            return None;
        }
        if self.river_strength(wx, wz) < 0.6 {
            return None;
        }
        let mut lx = None;
        for k in 3..=12i32 {
            let cc = self.column_info(wx - k, wz);
            if cc.height > SEA_LEVEL && cc.biome != Biome::Ocean && cc.biome != Biome::Beach {
                if cc.height > SEA_LEVEL + 6 {
                    return None;
                }
                lx = Some(wx - k);
                break;
            }
        }
        let mut rx = None;
        for k in 3..=12i32 {
            let cc = self.column_info(wx + k, wz);
            if cc.height > SEA_LEVEL && cc.biome != Biome::Ocean && cc.biome != Biome::Beach {
                if cc.height > SEA_LEVEL + 6 {
                    return None;
                }
                rx = Some(wx + k);
                break;
            }
        }
        let (lx, rx) = (lx?, rx?);
        let hl = self.column_info(lx, wz).height;
        let hr = self.column_info(rx, wz).height;
        let deck_y = hl.max(hr).max(SEA_LEVEL + 1);
        Some((lx, rx, deck_y))
    }

    /// Wooden plank bridge with log pillars down to the riverbed and plank/log railings.
    fn build_bridge(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, lx: i32, rx: i32, dy: i32) {
        let _ = wx;
        for x in (lx - 1)..=(rx + 1) {
            for z in (wz - 2)..=(wz + 2) {
                for y in (dy + 1)..=(dy + 5) {
                    self.stamp(blocks, cx, cz, x, y, z, AIR, true);
                }
            }
        }
        for x in lx..=rx {
            for z in (wz - 2)..=(wz + 2) {
                self.stamp(blocks, cx, cz, x, dy, z, OAK_PLANKS, true);
            }
        }
        // embankment fill at both ends down to the ground
        for &ex in &[lx, rx] {
            for z in (wz - 2)..=(wz + 2) {
                let g = self.column_info(ex, z).height;
                for y in (g + 1)..dy {
                    self.stamp(blocks, cx, cz, ex, y, z, COBBLE, true);
                }
            }
        }
        // log pillars into the riverbed along both deck edges
        for x in lx..=rx {
            let g_edge = (self.column_info(x, wz - 2).height).min(self.column_info(x, wz + 2).height);
            for z in [wz - 2, wz + 2] {
                if g_edge <= SEA_LEVEL {
                    let g = self.column_info(x, z).height;
                    if g > SEA_LEVEL {
                        continue;
                    }
                    for y in (g + 1)..dy {
                        self.stamp(blocks, cx, cz, x, y, z, OAK_LOG, true);
                    }
                }
            }
        }
        // railings: plank rail on the outer edges, log posts every 4 blocks
        for x in lx..=rx {
            let post = (x - lx) % 4 == 0 || x == rx;
            for z in [wz - 2, wz + 2] {
                if post {
                    self.stamp(blocks, cx, cz, x, dy + 1, z, OAK_LOG, true);
                    self.stamp(blocks, cx, cz, x, dy + 2, z, OAK_LOG, true);
                } else {
                    self.stamp(blocks, cx, cz, x, dy + 1, z, OAK_PLANKS, true);
                }
            }
        }
        // a modest arched cap of planks over the middle is skipped: flat deck stays walkable
        let _ = cz;
    }

    fn build_swamp_hut(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, gy: i32) {
        let floor_y = gy + 3;
        // log stilts from the ground up to the floor
        for &(dx, dz) in &[(-2i32, -2i32), (2, -2), (-2, 2), (2, 2), (0, -2), (0, 2)] {
            let g0 = self.column_info(wx + dx, wz + dz).height.min(floor_y);
            for y in (g0 + 1)..=floor_y {
                self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, OAK_LOG, true);
            }
        }
        for dz in -2..=2 {
            for dx in -2..=2 {
                self.stamp(blocks, cx, cz, wx + dx, floor_y, wz + dz, OAK_PLANKS, true);
                if dx.abs() == 2 || dz.abs() == 2 {
                    for h in 1..=3 {
                        let corner = dx.abs() == 2 && dz.abs() == 2;
                        let door = dz == 2 && dx == 0 && h <= 2;
                        let window = h == 2 && !corner && !door && ((dx == 0 && dz.abs() == 2) || (dz == 0 && dx.abs() == 2));
                        let id = if corner {
                            OAK_LOG
                        } else if door {
                            AIR
                        } else if window {
                            GLASS
                        } else {
                            OAK_PLANKS
                        };
                        self.stamp(blocks, cx, cz, wx + dx, floor_y + h, wz + dz, id, true);
                    }
                }
            }
        }
        for dz in -3i32..=3 {
            for dx in -3i32..=3 {
                if dx.abs() == 3 && dz.abs() == 3 {
                    continue;
                }
                self.stamp(blocks, cx, cz, wx + dx, floor_y + 4, wz + dz, OAK_PLANKS, false);
            }
        }
        for dz in -1..=1 {
            for dx in -1..=1 {
                self.stamp(blocks, cx, cz, wx + dx, floor_y + 5, wz + dz, OAK_PLANKS, false);
            }
        }
        self.stamp(blocks, cx, cz, wx + 1, floor_y + 1, wz + 1, CHEST, true);
        self.stamp(blocks, cx, cz, wx - 1, floor_y + 1, wz - 1, CRAFTING_TABLE, true);
    }

    fn build_mansion(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, gy: i32) {
        let y0 = gy + 1;
        let top = y0 + 12;
        // foundation, both floors, roof and cleared interior
        for dz in -4i32..=4 {
            for dx in -6i32..=6 {
                self.stamp(blocks, cx, cz, wx + dx, y0, wz + dz, OAK_PLANKS, true);
                self.stamp(blocks, cx, cz, wx + dx, y0 + 6, wz + dz, OAK_PLANKS, true);
                self.stamp(blocks, cx, cz, wx + dx, top, wz + dz, OAK_PLANKS, true);
                if dx.abs() < 6 && dz.abs() < 4 {
                    for y in (y0 + 1)..top {
                        self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, AIR, true);
                    }
                }
            }
        }
        // two-storey walls with windows and a front door on the ground floor
        for h in 0..12i32 {
            let y = y0 + 1 + h;
            let upper = y > y0 + 6;
            for dz in -4i32..=4 {
                for dx in -6i32..=6 {
                    if dx.abs() != 6 && dz.abs() != 4 {
                        continue;
                    }
                    let corner = dx.abs() == 6 && dz.abs() == 4;
                    let door = !upper && dz == 4 && dx.abs() <= 1 && h <= 1;
                    let window = !corner && !door && (h % 5 == 2) && (dx + dz) % 2 == 0;
                    let beam = h == 0 || h == 6 || h == 11;
                    let id = if corner {
                        OAK_LOG
                    } else if door {
                        AIR
                    } else if window {
                        GLASS
                    } else if beam {
                        OAK_LOG
                    } else {
                        OAK_PLANKS
                    };
                    self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, id, true);
                }
            }
        }
        // ground-floor divider with a doorway
        for dx in -5..=5i32 {
            for h in 0..5 {
                if dx.abs() <= 1 && h <= 1 {
                    continue;
                }
                self.stamp(blocks, cx, cz, wx + dx, y0 + 1 + h, wz, OAK_PLANKS, true);
            }
        }
        // furniture: chests on both floors, bookshelves, furnace, crafting table, torches
        for &(dx, dz) in &[(-5i32, -3i32), (5, -3), (-5, 3), (5, 3)] {
            self.stamp(blocks, cx, cz, wx + dx, y0 + 1, wz + dz, CHEST, true);
            self.stamp(blocks, cx, cz, wx + dx, y0 + 7, wz + dz, CHEST, true);
        }
        for dx in -4..=-2i32 {
            self.stamp(blocks, cx, cz, wx + dx, y0 + 1, wz - 3, BOOKSHELF, true);
        }
        self.stamp(blocks, cx, cz, wx + 3, y0 + 1, wz - 3, FURNACE, true);
        self.stamp(blocks, cx, cz, wx + 4, y0 + 1, wz - 3, CRAFTING_TABLE, true);
        for &(dx, dz) in &[(-3i32, 0i32), (3, 0)] {
            self.stamp(blocks, cx, cz, wx + dx, y0 + 1, wz + dz, TORCH, true);
            self.stamp(blocks, cx, cz, wx + dx, y0 + 7, wz + dz, TORCH, true);
        }
        // corner log towers with glowstone finials
        for &(dx, dz) in &[(-6i32, -4i32), (6, -4), (-6, 4), (6, 4)] {
            for y in (y0 + 1)..=(top + 3) {
                self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, OAK_LOG, true);
            }
            self.stamp(blocks, cx, cz, wx + dx, top + 4, wz + dz, GLOWSTONE, true);
        }
    }

    fn build_ruin(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, gy: i32) {
        let s = self.seed;
        for dz in -2..=2 {
            for dx in -2..=2 {
                let h = hash3(wx + dx, 1, wz + dz, s.wrapping_add(1800));
                if h % 5 == 0 {
                    continue;
                }
                let id = match h % 7 {
                    0 => MOSSY_COBBLE,
                    1 => STONE_BRICKS,
                    _ => COBBLE,
                };
                self.stamp(blocks, cx, cz, wx + dx, gy, wz + dz, id, true);
            }
        }
        for dz in -2..=2i32 {
            for dx in -2..=2i32 {
                if dx.abs() != 2 && dz.abs() != 2 {
                    continue;
                }
                let h = hash3(wx + dx, 2, wz + dz, s.wrapping_add(1801));
                let height = (h % 4) as i32;
                for y in 1..=height {
                    let id = match (h >> 4) % 6 {
                        0 => MOSSY_COBBLE,
                        1 => STONE_BRICKS,
                        _ => COBBLE,
                    };
                    self.stamp(blocks, cx, cz, wx + dx, gy + y, wz + dz, id, true);
                }
            }
        }
        self.stamp(blocks, cx, cz, wx, gy + 1, wz, CHEST, true);
    }

    /// Cherry shrine site: a small grove shrine among cherry trees.
    pub fn cherry_shrine_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(15000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * CHERRY_SHRINE_CELL + 32 + ((hv % 160) as i32);
        let wz = gz * CHERRY_SHRINE_CELL + 32 + (((hv >> 8) % 160) as i32);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -4..=4i32 { for dx in -4..=4i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if c.biome != Biome::CherryGrove || c.height <= SEA_LEVEL + 1 || c.height > WORLD_HEIGHT as i32 - 14 { return None; }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 5 { return None; }
        Some((wx, wz, hi))
    }

    fn build_cherry_shrine(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        for dz in -3..=3i32 { for dx in -3..=3i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 {
                self.stamp(blocks, cx, cz, gx, y, gz, COBBLE, true);
            }
            let edge = dx.abs() == 3 || dz.abs() == 3;
            self.stamp(blocks, cx, cz, gx, y0, gz, if edge { COBBLE } else { OAK_PLANKS }, true);
            for y in 1..=6 { self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true); }
        }}
        for (dx, dz) in [(-2i32, -2i32), (2, -2), (-2, 2), (2, 2)] {
            for y in 1..=4 { self.stamp(blocks, cx, cz, wx + dx, y0 + y, wz + dz, CHERRY_LOG, true); }
        }
        for dz in -3..=3i32 { for dx in -3..=3i32 {
            let roof = if dx.abs() <= 1 && dz.abs() <= 1 { CHERRY_LEAVES } else { OAK_PLANKS };
            self.stamp(blocks, cx, cz, wx + dx, y0 + 5, wz + dz, roof, true);
            if dx.abs() <= 2 && dz.abs() <= 2 && !(dx.abs() == 2 && dz.abs() == 2) {
                self.stamp(blocks, cx, cz, wx + dx, y0 + 6, wz + dz, CHERRY_LEAVES, true);
            }
        }}
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz - 1, CHEST, true);
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz + 1, TORCH, true);
        for &(dx, dz) in &[(-3i32, 0i32), (3, 0), (0, -3), (-2, 3), (2, -3)] {
            self.stamp(blocks, cx, cz, wx + dx, y0 + 1, wz + dz, BLUE_FLOWER, false);
        }
    }

    /// Ancient Crypt site: a flat dry temperate cell one in three.
    pub fn crypt_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(21000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * CRYPT_CELL + 40 + ((hv % 200) as i32);
        let wz = gz * CRYPT_CELL + 40 + (((hv >> 8) % 200) as i32);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -6..=6i32 { for dx in -6..=6i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if !matches!(c.biome, Biome::Plains | Biome::Forest | Biome::DarkForest | Biome::Swamp | Biome::Moor | Biome::BirchGrove) {
                return None;
            }
            if c.height <= SEA_LEVEL + 1 || c.height > WORLD_HEIGHT as i32 - 18 || c.ravine > 0.2 { return None; }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 5 { return None; }
        if self.near_village(wx, wz, 14) || self.near_monument(wx, wz, 10) { return None; }
        Some((wx, wz, hi))
    }

    fn build_crypt(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        let s = self.seed.wrapping_add(21010);
        let brick = |x: i32, y: i32, z: i32| -> u8 {
            match hash3(x, y, z, s) % 100 {
                0..=22 => MOSSY_COBBLE,
                23..=40 => COBBLE,
                _ => STONE_BRICKS,
            }
        };
        for dz in -6..=6i32 { for dx in -6..=6i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 {
                self.stamp(blocks, cx, cz, gx, y, gz, COBBLE, true);
            }
            let edge = dx.abs() == 6 || dz.abs() == 6;
            let floor = if (dx + dz) % 6 == 0 { MOSSY_COBBLE } else { STONE_BRICKS };
            self.stamp(blocks, cx, cz, gx, y0, gz, floor, true);
            for y in 1..=8 {
                self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true);
            }
            if edge {
                let corner = dx.abs() == 6 && dz.abs() == 6;
                for y in 1..=5 {
                    let id = if corner { OBSIDIAN } else { brick(gx, y0 + y, gz) };
                    self.stamp(blocks, cx, cz, gx, y0 + y, gz, id, true);
                }
            }
            // stepped stone-brick roof with a gold-capped spire
            let r = dx.abs().max(dz.abs());
            if r <= 6 {
                self.stamp(blocks, cx, cz, gx, y0 + 6, gz, brick(gx, y0 + 6, gz), true);
            }
            if dx.abs() <= 4 && dz.abs() <= 4 {
                self.stamp(blocks, cx, cz, gx, y0 + 7, gz, if r <= 2 { OBSIDIAN } else { STONE_BRICKS }, true);
            }
            if dx.abs() <= 2 && dz.abs() <= 2 {
                self.stamp(blocks, cx, cz, gx, y0 + 8, gz, STONE_BRICKS, true);
            }
        }}
        // doorway on the +Z side
        for dx in -1..=1i32 {
            for y in 1..=3 {
                self.stamp(blocks, cx, cz, wx + dx, y0 + y, wz + 6, AIR, true);
            }
        }
        // spire finial
        self.stamp(blocks, cx, cz, wx, y0 + 9, wz, OBSIDIAN, true);
        self.stamp(blocks, cx, cz, wx, y0 + 10, wz, GOLD_BLOCK, true);
        // interior pillars
        for &(px, pz) in &[(-3i32, -3i32), (3, -3), (-3, 3), (3, 3)] {
            for y in 1..=4 {
                self.stamp(blocks, cx, cz, wx + px, y0 + y, wz + pz, OBSIDIAN, true);
            }
        }
        // altar, guarantee chest and torches
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz, OBSIDIAN, true);
        self.stamp(blocks, cx, cz, wx, y0 + 2, wz, GOLD_BLOCK, true);
        self.stamp(blocks, cx, cz, wx, y0 + 3, wz, OBSIDIAN, true);
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz - 3, CHEST, true);
        for &(tx, tz) in &[(-4i32, -4i32), (4, -4), (-4, 4), (4, 4)] {
            self.stamp(blocks, cx, cz, wx + tx, y0 + 1, wz + tz, TORCH, true);
        }
    }

    /// Trial Arena site: a flat desert/savanna/badlands cell one in three.
    pub fn arena_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(22000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * ARENA_CELL + 44 + ((hv % 220) as i32);
        let wz = gz * ARENA_CELL + 44 + (((hv >> 8) % 220) as i32);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -8..=8i32 { for dx in -8..=8i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if !matches!(c.biome, Biome::Desert | Biome::Savanna | Biome::Badlands) { return None; }
            if c.height <= SEA_LEVEL + 1 || c.height > WORLD_HEIGHT as i32 - 18 || c.ravine > 0.2 { return None; }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 6 { return None; }
        if self.near_village(wx, wz, 14) || self.near_monument(wx, wz, 10) { return None; }
        Some((wx, wz, hi))
    }

    fn build_arena(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        let s = self.seed.wrapping_add(22010);
        for dz in -8..=8i32 { for dx in -8..=8i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 {
                self.stamp(blocks, cx, cz, gx, y, gz, SANDSTONE, true);
            }
            let ring = dx.abs().max(dz.abs());
            let floor = if ring == 8 {
                if (dx + dz) % 3 == 0 { COBBLE } else { STONE_BRICKS }
            } else if (dx + dz).rem_euclid(4) == 0 {
                STONE_BRICKS
            } else if (dx - dz).rem_euclid(3) == 0 {
                RED_SAND
            } else {
                SANDSTONE
            };
            self.stamp(blocks, cx, cz, gx, y0, gz, floor, true);
            for y in 1..=9 {
                self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true);
            }
            if ring == 8 {
                let gate = (dx.abs() <= 1 && dz.abs() == 8) || (dz.abs() <= 1 && dx.abs() == 8);
                for y in 1..=2 {
                    let id = if gate {
                        AIR
                    } else if hash3(gx, y0 + y, gz, s) % 100 < 25 {
                        SANDSTONE
                    } else {
                        STONE_BRICKS
                    };
                    self.stamp(blocks, cx, cz, gx, y0 + y, gz, id, true);
                }
                if (dx.abs() == 8 && dz.abs() == 8) || (dx.abs() == 8 && dz.abs() == 4) || (dz.abs() == 8 && dx.abs() == 4) {
                    self.stamp(blocks, cx, cz, gx, y0 + 3, gz, SANDSTONE, true);
                    self.stamp(blocks, cx, cz, gx, y0 + 4, gz, GOLD_BLOCK, true);
                }
            }
        }}
        // four tall corner pillars with torches
        for &(px, pz) in &[(-5i32, -5i32), (5, -5), (-5, 5), (5, 5)] {
            for y in 1..=6 {
                self.stamp(blocks, cx, cz, wx + px, y0 + y, wz + pz, if y == 6 { GOLD_BLOCK } else { SANDSTONE }, true);
            }
            self.stamp(blocks, cx, cz, wx + px, y0 + 7, wz + pz, TORCH, true);
        }
        // prize pedestal with the arena chest
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz - 5, GOLD_BLOCK, true);
        self.stamp(blocks, cx, cz, wx, y0 + 2, wz - 5, CHEST, true);
        // central brazier ring
        for &(px, pz) in &[(-2i32, 0i32), (2, 0), (0, -2), (0, 2)] {
            self.stamp(blocks, cx, cz, wx + px, y0 + 1, wz + pz, STONE_BRICKS, true);
            self.stamp(blocks, cx, cz, wx + px, y0 + 2, wz + pz, TORCH, true);
        }
    }

    /// True when (wx, wz) lies inside an Ancient Crypt footprint.
    pub fn crypt_contains(&self, wx: i32, wz: i32) -> bool {
        let gx = wx.div_euclid(CRYPT_CELL);
        let gz = wz.div_euclid(CRYPT_CELL);
        for dz in -1..=1 {
            for dx in -1..=1 {
                if let Some((sx, sz, _)) = self.crypt_site(gx + dx, gz + dz) {
                    if (wx - sx).abs() <= 7 && (wz - sz).abs() <= 7 {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// True when (wx, wz) lies inside a Trial Arena footprint.
    pub fn arena_contains(&self, wx: i32, wz: i32) -> bool {
        let gx = wx.div_euclid(ARENA_CELL);
        let gz = wz.div_euclid(ARENA_CELL);
        for dz in -1..=1 {
            for dx in -1..=1 {
                if let Some((sx, sz, _)) = self.arena_site(gx + dx, gz + dz) {
                    if (wx - sx).abs() <= 9 && (wz - sz).abs() <= 9 {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Obsidian Forge site: flat volcanic cell one in three.
    pub fn forge_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(23000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * FORGE_CELL + 32 + ((hv % 180) as i32);
        let wz = gz * FORGE_CELL + 32 + (((hv >> 8) % 180) as i32);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -5..=5i32 { for dx in -5..=5i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if c.biome != Biome::VolcanicWastes { return None; }
            if c.height <= SEA_LEVEL + 1 || c.height > WORLD_HEIGHT as i32 - 16 || c.ravine > 0.2 { return None; }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 5 { return None; }
        if self.near_village(wx, wz, 12) { return None; }
        Some((wx, wz, hi))
    }

    fn build_forge(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        let s = self.seed.wrapping_add(23010);
        for dz in -4..=4i32 { for dx in -4..=4i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 {
                self.stamp(blocks, cx, cz, gx, y, gz, STONE, true);
            }
            let edge = dx.abs() == 4 || dz.abs() == 4;
            let basin = dx.abs() <= 1 && dz.abs() <= 1;
            let floor = if basin {
                LAVA
            } else if dx.abs() <= 2 && dz.abs() <= 2 {
                OBSIDIAN
            } else if edge {
                if (dx + dz).rem_euclid(3) == 0 { OBSIDIAN } else { STONE_BRICKS }
            } else if hash3(gx, y0, gz, s) % 4 == 0 {
                COBBLE
            } else {
                STONE_BRICKS
            };
            self.stamp(blocks, cx, cz, gx, y0, gz, floor, true);
            for y in 1..=6 {
                self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true);
            }
        }}
        // 4 obsidian pillars with stone caps
        for &(px, pz) in &[(-4i32, -4i32), (4, -4), (-4, 4), (4, 4)] {
            for y in 1..=4 {
                self.stamp(blocks, cx, cz, wx + px, y0 + y, wz + pz, OBSIDIAN, true);
            }
            self.stamp(blocks, cx, cz, wx + px, y0 + 5, wz + pz, STONE_BRICKS, true);
            self.stamp(blocks, cx, cz, wx + px, y0 + 6, wz + pz, GOLD_BLOCK, true);
        }
        // roof ring with open oculus over the lava basin
        for dz in -3..=3i32 { for dx in -3..=3i32 {
            if dx.abs() <= 1 && dz.abs() <= 1 { continue; }
            if dx.abs() == 3 || dz.abs() == 3 {
                self.stamp(blocks, cx, cz, wx + dx, y0 + 4, wz + dz, if (dx + dz) % 2 == 0 { STONE_BRICKS } else { OBSIDIAN }, true);
            }
        }}
        // anvil, furnace and chest
        self.stamp(blocks, cx, cz, wx - 3, y0 + 1, wz, ANVIL, true);
        self.stamp(blocks, cx, cz, wx + 3, y0 + 1, wz, FURNACE, true);
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz - 3, CHEST, true);
        for &(tx, tz) in &[(-3i32, 3i32), (3, 3)] {
            self.stamp(blocks, cx, cz, wx + tx, y0 + 1, wz + tz, TORCH, true);
        }
    }

    /// Nomad camp site: flat golden steppe cell one in three.
    pub fn camp_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(24000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * CAMP_CELL + 32 + ((hv % 160) as i32);
        let wz = gz * CAMP_CELL + 32 + (((hv >> 8) % 160) as i32);
        let center = self.column_info(wx, wz);
        if !matches!(center.biome, Biome::GoldenSteppe | Biome::Plains | Biome::FlowerMeadow | Biome::Moor | Biome::BirchGrove) {
            return None;
        }
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -5..=5i32 { for dx in -5..=5i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if matches!(c.biome, Biome::Ocean | Biome::FrozenOcean | Biome::Beach | Biome::Swamp) {
                return None;
            }
            if c.height <= SEA_LEVEL + 1 || c.height > WORLD_HEIGHT as i32 - 16 || c.ravine > 0.2 { return None; }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 7 { return None; }
        if self.near_village(wx, wz, 12) { return None; }
        Some((wx, wz, hi))
    }

    fn build_camp(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        for dz in -4..=4i32 { for dx in -4..=4i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 {
                self.stamp(blocks, cx, cz, gx, y, gz, DIRT, true);
            }
            for y in 1..=4 {
                self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true);
            }
        }}
        // two wool tents: white on the west, orange on the east
        for (ux, wool) in [(-2i32, WOOL_WHITE), (2i32, WOOL_ORANGE)] {
            for dz in -2..=2i32 { for dx in -1..=1i32 {
                let gx = wx + ux + dx;
                let gz = wz + dz;
                let wall = dz.abs() == 2 || dx.abs() == 1;
                if wall && dz != 0 {
                    for y in 1..=2 {
                        self.stamp(blocks, cx, cz, gx, y0 + y, gz, if y == 1 { OAK_FENCE } else { wool }, true);
                    }
                }
            }}
            // sloped wool roof (3 rows high ridge)
            for dz in -2..=2i32 {
                self.stamp(blocks, cx, cz, wx + ux, y0 + 3, wz + dz, wool, true);
                if dz.abs() <= 1 {
                    self.stamp(blocks, cx, cz, wx + ux - 1, y0 + 3, wz + dz, wool, true);
                    self.stamp(blocks, cx, cz, wx + ux + 1, y0 + 3, wz + dz, wool, true);
                }
            }
            self.stamp(blocks, cx, cz, wx + ux, y0 + 4, wz, WOOL_YELLOW, true);
            // tent pole
            self.stamp(blocks, cx, cz, wx + ux, y0 + 1, wz, OAK_FENCE, true);
            self.stamp(blocks, cx, cz, wx + ux, y0 + 2, wz, OAK_FENCE, true);
        }
        // central camp chest and torches
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz, CHEST, true);
        for &(tx, tz) in &[(-3i32, -3i32), (3, -3), (-3, 3), (3, 3)] {
            self.stamp(blocks, cx, cz, wx + tx, y0 + 1, wz + tz, TORCH, true);
        }
    }

    /// True when (wx, wz) lies inside an Obsidian Forge footprint.
    pub fn forge_contains(&self, wx: i32, wz: i32) -> bool {
        let gx = wx.div_euclid(FORGE_CELL);
        let gz = wz.div_euclid(FORGE_CELL);
        for dz in -1..=1 {
            for dx in -1..=1 {
                if let Some((sx, sz, _)) = self.forge_site(gx + dx, gz + dz) {
                    if (wx - sx).abs() <= 6 && (wz - sz).abs() <= 6 {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// True when (wx, wz) lies inside a Nomad Camp footprint.
    pub fn camp_contains(&self, wx: i32, wz: i32) -> bool {
        let gx = wx.div_euclid(CAMP_CELL);
        let gz = wz.div_euclid(CAMP_CELL);
        for dz in -1..=1 {
            for dx in -1..=1 {
                if let Some((sx, sz, _)) = self.camp_site(gx + dx, gz + dz) {
                    if (wx - sx).abs() <= 5 && (wz - sz).abs() <= 5 {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Trading Post site: a flat roadside post one in three cells.
    pub fn tradepost_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(29000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * TRADEPOST_CELL + 40 + ((hv % 220) as i32);
        let wz = gz * TRADEPOST_CELL + 40 + (((hv >> 8) % 220) as i32);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -5..=5i32 { for dx in -5..=5i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if !matches!(c.biome, Biome::Plains | Biome::Forest | Biome::Savanna | Biome::GoldenSteppe | Biome::Moor | Biome::FlowerMeadow | Biome::BirchGrove) {
                return None;
            }
            if c.height <= SEA_LEVEL + 1 || c.height > WORLD_HEIGHT as i32 - 14 || c.ravine > 0.2 { return None; }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 5 { return None; }
        if self.near_village(wx, wz, 14) || self.near_monument(wx, wz, 10) { return None; }
        Some((wx, wz, hi))
    }

    fn build_tradepost(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        let s = self.seed.wrapping_add(29010);
        for dz in -5..=5i32 { for dx in -5..=5i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 {
                self.stamp(blocks, cx, cz, gx, y, gz, DIRT, true);
            }
            let floor = if dx.abs() <= 4 && dz.abs() <= 4 {
                if hash3(gx, y0, gz, s) % 5 == 0 { COBBLE } else { OAK_PLANKS }
            } else {
                GRASS
            };
            self.stamp(blocks, cx, cz, gx, y0, gz, floor, true);
            for y in 1..=6 {
                self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true);
            }
        }}
        // 4 oak posts and a striped wool awning
        for &(px, pz) in &[(-3i32, -2i32), (3, -2), (-3, 2), (3, 2)] {
            for y in 1..=4 {
                self.stamp(blocks, cx, cz, wx + px, y0 + y, wz + pz, OAK_LOG, true);
            }
        }
        for dz in -2..=2i32 { for dx in -3..=3i32 {
            if dx.abs() == 3 && dz.abs() == 2 { continue; }
            let id = if (dx + dz).rem_euclid(2) == 0 { WOOL_WHITE } else { WOOL_RED };
            self.stamp(blocks, cx, cz, wx + dx, y0 + 5, wz + dz, id, true);
        }}
        self.stamp(blocks, cx, cz, wx, y0 + 6, wz, WOOL_WHITE, true);
        // wooden counter, barrels and a chest behind it
        for dx in -2..=2i32 {
            let id = if dx == 0 { TABLE } else if dx % 2 == 0 { TABLE } else { OAK_SLAB };
            self.stamp(blocks, cx, cz, wx + dx, y0 + 1, wz + 2, id, true);
        }
        self.stamp(blocks, cx, cz, wx - 3, y0 + 1, wz - 2, BARREL, true);
        self.stamp(blocks, cx, cz, wx + 3, y0 + 1, wz - 2, BARREL, true);
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz - 3, CHEST, true);
        for &(tx, tz) in &[(-3i32, 2i32), (3, 2)] {
            self.stamp(blocks, cx, cz, wx + tx, y0 + 1, wz + tz - 1, TORCH, true);
        }
    }

    /// Hermit Hut site: a tiny hut in a quiet woodland cell one in three.
    pub fn hermit_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(30000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * HERMIT_CELL + 32 + ((hv % 160) as i32);
        let wz = gz * HERMIT_CELL + 32 + (((hv >> 8) % 160) as i32);
        let c = self.column_info(wx, wz);
        if !matches!(c.biome, Biome::Forest | Biome::Taiga | Biome::Swamp | Biome::DarkForest | Biome::AutumnForest | Biome::BirchGrove) {
            return None;
        }
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -3..=3i32 { for dx in -3..=3i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if !matches!(c.biome, Biome::Forest | Biome::Taiga | Biome::Swamp | Biome::DarkForest | Biome::AutumnForest | Biome::BirchGrove) {
                return None;
            }
            if c.height <= SEA_LEVEL + 1 || c.height > WORLD_HEIGHT as i32 - 14 || c.ravine > 0.2 { return None; }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 4 { return None; }
        if self.near_village(wx, wz, 12) || self.near_monument(wx, wz, 10) { return None; }
        Some((wx, wz, hi))
    }

    fn build_hermit(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        let s = self.seed.wrapping_add(30010);
        for dz in -3..=3i32 { for dx in -3..=3i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 {
                self.stamp(blocks, cx, cz, gx, y, gz, DIRT, true);
            }
            self.stamp(blocks, cx, cz, gx, y0, gz, PODZOL, true);
            for y in 1..=5 {
                self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true);
            }
        }}
        // 5x5 hut with log corners, plank walls and a leaf-and-plank roof
        for dz in -2..=2i32 { for dx in -2..=2i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let edge = dx.abs() == 2 || dz.abs() == 2;
            let corner = dx.abs() == 2 && dz.abs() == 2;
            let door = dx == 0 && dz == 2;
            let window = edge && !corner && !door && ((dx == 0 && dz.abs() == 2) || (dz == 0 && dx.abs() == 2));
            for h in 1..=3 {
                let id = if !edge {
                    AIR
                } else if corner {
                    OAK_LOG
                } else if door && h <= 2 {
                    AIR
                } else if window && h == 2 {
                    GLASS
                } else if hash3(gx, y0 + h, gz, s) % 5 == 0 {
                    MOSSY_COBBLE
                } else {
                    OAK_PLANKS
                };
                self.stamp(blocks, cx, cz, gx, y0 + h, gz, id, true);
            }
            let roof = if dx.abs() <= 1 && dz.abs() <= 1 { MOSSY_COBBLE } else if (dx + dz).rem_euclid(2) == 0 { OAK_PLANKS } else { OAK_LEAVES };
            self.stamp(blocks, cx, cz, gx, y0 + 4, gz, roof, true);
        }}
        // herb garden, chest and a furnace corner
        self.stamp(blocks, cx, cz, wx - 1, y0 + 1, wz - 1, CHEST, true);
        self.stamp(blocks, cx, cz, wx + 1, y0 + 1, wz - 1, FURNACE, true);
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz - 2, TORCH, true);
        for &(dx, dz) in &[(3i32, -1i32), (3, 1), (2, 2), (3, 2), (-3, 0)] {
            let g = self.column_info(wx + dx, wz + dz).height;
            let id = match (dx + dz).rem_euclid(3) { 0 => GLOW_MUSHROOM, 1 => CAVE_MUSHROOM, _ => CAVE_MOSS };
            self.stamp(blocks, cx, cz, wx + dx, g + 1, wz + dz, id, false);
        }
    }

    /// Crystal Vault site: an underground chamber in a buried cell one in three.
    pub fn crystal_vault_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(27000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * VAULT_CELL + 24 + ((hv % 140) as i32);
        let wz = gz * VAULT_CELL + 24 + (((hv >> 8) % 140) as i32);
        let wy = 10 + ((hv >> 16) % 20) as i32;
        for &(dx, dz) in &[(0i32, 0i32), (-7, 0), (7, 0), (0, -7), (0, 7), (-6, -6), (6, 6)] {
            let c = self.column_info(wx + dx, wz + dz);
            if matches!(c.biome, Biome::Ocean | Biome::FrozenOcean | Biome::Beach) || c.height < wy + 16 || c.height > WORLD_HEIGHT as i32 - 10 {
                return None;
            }
        }
        Some((wx, wz, wy))
    }

    fn build_crystal_vault(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, wy: i32) {
        let s = self.seed.wrapping_add(27010);
        for dz in -6..=6i32 { for dx in -6..=6i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let edge = dx.abs() == 6 || dz.abs() == 6;
            let h = hash3(gx, wy, gz, s) % 100;
            let floor = if (dx + dz).rem_euclid(4) == 0 { AMETHYST_BLOCK } else if h < 20 { GEODE_SHELL } else { STONE_BRICKS };
            self.stamp(blocks, cx, cz, gx, wy - 1, gz, floor, true);
            for y in wy..=(wy + 5) {
                let id = if edge || y == wy + 5 {
                    let hv = hash3(gx, y, gz, s) % 100;
                    if hv < 18 {
                        AMETHYST_BLOCK
                    } else {
                        GEODE_SHELL
                    }
                } else {
                    AIR
                };
                self.stamp(blocks, cx, cz, gx, y, gz, id, true);
            }
        }}
        for &(px, pz) in &[(-3i32, -3i32), (3, -3), (-3, 3), (3, 3)] {
            for y in 0..=4 {
                let id = if y % 2 == 0 { AMETHYST_BLOCK } else { GEODE_SHELL };
                self.stamp(blocks, cx, cz, wx + px, wy + y, wz + pz, id, true);
            }
        }
        self.stamp(blocks, cx, cz, wx, wy, wz, GOLD_BLOCK, true);
        self.stamp(blocks, cx, cz, wx, wy + 1, wz, AMETHYST_BLOCK, true);
        self.stamp(blocks, cx, cz, wx - 2, wy, wz - 3, CHEST, true);
        self.stamp(blocks, cx, cz, wx + 2, wy, wz + 3, CHEST, true);
        for &(lx, lz) in &[(-4i32, 4i32), (4, -4)] {
            self.stamp(blocks, cx, cz, wx + lx, wy, wz + lz, SEA_LANTERN, true);
        }
    }

    /// Deep Forge site: a buried smithy one in three cells.
    pub fn deep_forge_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(28000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * DEEP_FORGE_CELL + 24 + ((hv % 144) as i32);
        let wz = gz * DEEP_FORGE_CELL + 24 + (((hv >> 8) % 144) as i32);
        let wy = 8 + ((hv >> 16) % 16) as i32;
        for &(dx, dz) in &[(0i32, 0i32), (-5, -5), (5, 5), (-5, 5), (5, -5)] {
            let c = self.column_info(wx + dx, wz + dz);
            if matches!(c.biome, Biome::Ocean | Biome::FrozenOcean | Biome::Beach) || c.height < wy + 14 || c.height > WORLD_HEIGHT as i32 - 8 {
                return None;
            }
        }
        Some((wx, wz, wy))
    }

    fn build_deep_forge(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, wy: i32) {
        let s = self.seed.wrapping_add(28010);
        for dz in -4..=4i32 { for dx in -4..=4i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let edge = dx.abs() == 4 || dz.abs() == 4;
            let basin = (-3..=-2).contains(&dx) && (-3..=-2).contains(&dz);
            let floor = if basin {
                LAVA
            } else if hash3(gx, wy - 1, gz, s) % 5 == 0 {
                COBBLE
            } else {
                STONE_BRICKS
            };
            self.stamp(blocks, cx, cz, gx, wy - 1, gz, floor, true);
            for y in wy..=(wy + 4) {
                let id = if edge || y == wy + 4 {
                    if edge && y < wy + 4 && hash3(gx, y, gz, s) % 4 == 0 {
                        OBSIDIAN
                    } else {
                        STONE_BRICKS
                    }
                } else {
                    AIR
                };
                self.stamp(blocks, cx, cz, gx, y, gz, id, true);
            }
        }}
        for &(px, pz) in &[(-4i32, -4i32), (4, -4), (-4, 4), (4, 4)] {
            for y in 1..=3 {
                self.stamp(blocks, cx, cz, wx + px, wy + y, wz + pz, OBSIDIAN, true);
            }
        }
        self.stamp(blocks, cx, cz, wx + 2, wy, wz - 1, ANVIL, true);
        self.stamp(blocks, cx, cz, wx + 3, wy, wz - 2, FURNACE, true);
        self.stamp(blocks, cx, cz, wx + 3, wy, wz + 2, FURNACE, true);
        self.stamp(blocks, cx, cz, wx - 2, wy, wz + 3, CHEST, true);
        self.stamp(blocks, cx, cz, wx, wy + 1, wz + 2, TORCH, true);
        self.stamp(blocks, cx, cz, wx - 3, wy + 1, wz - 3, TORCH, true);
    }

    /// True when (wx, wz) lies inside a Crystal Vault footprint.
    pub fn vault_contains(&self, wx: i32, wz: i32) -> bool {
        let gx = wx.div_euclid(VAULT_CELL);
        let gz = wz.div_euclid(VAULT_CELL);
        for dz in -1..=1 {
            for dx in -1..=1 {
                if let Some((sx, sz, _)) = self.crystal_vault_site(gx + dx, gz + dz) {
                    if (wx - sx).abs() <= 8 && (wz - sz).abs() <= 8 {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// True when (wx, wz) lies inside a Deep Forge footprint.
    pub fn deep_forge_contains(&self, wx: i32, wz: i32) -> bool {
        let gx = wx.div_euclid(DEEP_FORGE_CELL);
        let gz = wz.div_euclid(DEEP_FORGE_CELL);
        for dz in -1..=1 {
            for dx in -1..=1 {
                if let Some((sx, sz, _)) = self.deep_forge_site(gx + dx, gz + dz) {
                    if (wx - sx).abs() <= 6 && (wz - sz).abs() <= 6 {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Colosseum site: a flat dry cell one in three with a Trial Altar at the centre.
    pub fn colosseum_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(26000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * COLOSSEUM_CELL + 48 + ((hv % 260) as i32);
        let wz = gz * COLOSSEUM_CELL + 48 + (((hv >> 8) % 260) as i32);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -7..=7i32 { for dx in -7..=7i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if !matches!(c.biome, Biome::Plains | Biome::Savanna | Biome::Desert | Biome::Badlands) { return None; }
            if c.height <= SEA_LEVEL + 1 || c.height > WORLD_HEIGHT as i32 - 16 || c.ravine > 0.2 { return None; }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 6 { return None; }
        if self.near_village(wx, wz, 18) || self.near_monument(wx, wz, 10) { return None; }
        Some((wx, wz, hi))
    }

    fn build_colosseum(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        let s = self.seed.wrapping_add(26010);
        for dz in -7..=7i32 { for dx in -7..=7i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 {
                self.stamp(blocks, cx, cz, gx, y, gz, SANDSTONE, true);
            }
            let ring = dx.abs().max(dz.abs());
            let floor = if ring == 7 {
                if hash3(gx, y0, gz, s) % 4 == 0 { COBBLE } else { STONE_BRICKS }
            } else if (dx + dz).rem_euclid(4) == 0 {
                STONE_BRICKS
            } else if (dx - dz).rem_euclid(3) == 0 {
                RED_SAND
            } else {
                SANDSTONE
            };
            self.stamp(blocks, cx, cz, gx, y0, gz, floor, true);
            for y in 1..=7 {
                self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true);
            }
            if ring == 7 {
                let gate = (dx.abs() <= 1 && dz.abs() == 7) || (dz.abs() <= 1 && dx.abs() == 7);
                for y in 1..=3 {
                    let id = if gate {
                        AIR
                    } else if y == 3 || hash3(gx, y0 + y, gz, s) % 100 < 20 {
                        STONE_BRICKS
                    } else {
                        COBBLE
                    };
                    self.stamp(blocks, cx, cz, gx, y0 + y, gz, id, true);
                }
                if (dx.abs() == 7 && dz.abs() == 7) || (dx.abs() == 7 && dz.abs() == 4) || (dz.abs() == 7 && dx.abs() == 4) {
                    self.stamp(blocks, cx, cz, gx, y0 + 4, gz, STONE_BRICKS, true);
                    self.stamp(blocks, cx, cz, gx, y0 + 5, gz, GOLD_BLOCK, true);
                }
            }
        }}
        for &(px, pz) in &[(-7i32, -7i32), (7, -7), (-7, 7), (7, 7)] {
            self.stamp(blocks, cx, cz, wx + px, y0 + 6, wz + pz, GOLD_BLOCK, true);
            self.stamp(blocks, cx, cz, wx + px, y0 + 7, wz + pz, TORCH, true);
        }
        // trial altar on a small pedestal at the centre
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz, TRIAL_ALTAR, true);
        self.stamp(blocks, cx, cz, wx - 2, y0 + 1, wz, TORCH, true);
        self.stamp(blocks, cx, cz, wx + 2, y0 + 1, wz, TORCH, true);
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz - 2, TORCH, true);
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz + 2, TORCH, true);
    }

    /// Sunken ruins site: a small ocean-floor ruin one in three cells.
    pub fn ruins_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(25000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * RUINS_CELL + 24 + ((hv % 112) as i32);
        let wz = gz * RUINS_CELL + 24 + (((hv >> 8) % 112) as i32);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -5..=5i32 { for dx in -5..=5i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if !matches!(c.biome, Biome::Ocean | Biome::FrozenOcean) { return None; }
            if c.height > SEA_LEVEL - 2 || c.height < SEA_LEVEL - 12 { return None; }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 5 { return None; }
        if self.near_monument(wx, wz, 8) { return None; }
        Some((wx, wz, hi))
    }

    fn build_ruins(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        let s = self.seed.wrapping_add(25010);
        for dz in -4..=4i32 { for dx in -4..=4i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 {
                self.stamp(blocks, cx, cz, gx, y, gz, if hash3(gx, y, gz, s) % 3 == 0 { GRAVEL } else { SAND }, true);
            }
            let h = hash3(gx, y0, gz, s) % 10;
            let floor = if h < 3 {
                SAND
            } else {
                match h % 4 {
                    0 => MOSSY_COBBLE,
                    1 => PRISMARINE,
                    _ => STONE_BRICKS,
                }
            };
            self.stamp(blocks, cx, cz, gx, y0, gz, floor, true);
            for y in 1..=6 {
                self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true);
            }
        }}
        // broken pillars of varying height
        for &(px, pz, h) in &[(-4i32, -4i32, 4i32), (4, -4, 2), (-4, 4, 3), (4, 4, 1), (0, -4, 3), (0, 4, 2)] {
            for y in 1..=h {
                let id = match hash3(wx + px, y0 + y, wz + pz, s) % 4 {
                    0 => MOSSY_COBBLE,
                    1 => PRISMARINE,
                    _ => STONE_BRICKS,
                };
                self.stamp(blocks, cx, cz, wx + px, y0 + y, wz + pz, id, true);
            }
            if h >= 3 {
                self.stamp(blocks, cx, cz, wx + px, y0 + h + 1, wz + pz, SEA_LANTERN, true);
            }
        }
        // half-buried wall segments
        for dx in -3..=3i32 {
            if dx % 3 == 0 { continue; }
            let h = if hash2(wx + dx, wz - 4, s) % 2 == 0 { 1 } else { 2 };
            for y in 1..=h {
                self.stamp(blocks, cx, cz, wx + dx, y0 + y, wz - 4, STONE_BRICKS, true);
            }
            let h2 = if hash2(wx + dx, wz + 4, s) % 3 == 0 { 2 } else { 1 };
            for y in 1..=h2 {
                self.stamp(blocks, cx, cz, wx + dx, y0 + y, wz + 4, MOSSY_COBBLE, true);
            }
        }
        // treasure chest at the center, flanked by sea lanterns
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz, CHEST, true);
        self.stamp(blocks, cx, cz, wx - 2, y0 + 1, wz, SEA_LANTERN, true);
        self.stamp(blocks, cx, cz, wx + 2, y0 + 1, wz, PRISMARINE, true);
    }

    /// True when (wx, wz) lies inside a Sunken Ruins footprint.
    pub fn ruins_contains(&self, wx: i32, wz: i32) -> bool {
        let gx = wx.div_euclid(RUINS_CELL);
        let gz = wz.div_euclid(RUINS_CELL);
        for dz in -1..=1 {
            for dx in -1..=1 {
                if let Some((sx, sz, _)) = self.ruins_site(gx + dx, gz + dz) {
                    if (wx - sx).abs() <= 6 && (wz - sz).abs() <= 6 {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Autumn cabin site: a cabin standing in an autumn forest.
    pub fn autumn_cabin_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(16000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * AUTUMN_CABIN_CELL + 32 + ((hv % 160) as i32);
        let wz = gz * AUTUMN_CABIN_CELL + 32 + (((hv >> 8) % 160) as i32);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -4..=4i32 { for dx in -4..=4i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if c.biome != Biome::AutumnForest || c.height <= SEA_LEVEL + 1 || c.height > WORLD_HEIGHT as i32 - 14 { return None; }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 5 { return None; }
        Some((wx, wz, hi))
    }

    fn build_autumn_cabin(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        for dz in -3..=3i32 { for dx in -4..=4i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 {
                self.stamp(blocks, cx, cz, gx, y, gz, DIRT, true);
            }
            self.stamp(blocks, cx, cz, gx, y0, gz, if dx.abs() <= 3 && dz.abs() <= 2 { OAK_PLANKS } else { PODZOL }, true);
            for y in 1..=5 { self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true); }
        }}
        for dz in -2..=2i32 { for dx in -3..=3i32 {
            let edge = dx.abs() == 3 || dz.abs() == 2;
            let corner = dx.abs() == 3 && dz.abs() == 2;
            let door = dx == 0 && dz == 2;
            let window = !corner && !door && ((dx == 0 && dz.abs() == 2) || (dz == 0 && dx.abs() == 3));
            let (gx, gz) = (wx + dx, wz + dz);
            for h in 1..=3 {
                let id = if !edge {
                    AIR
                } else if corner {
                    AUTUMN_LOG
                } else if door && h <= 2 {
                    AIR
                } else if window && h == 2 {
                    GLASS
                } else {
                    OAK_PLANKS
                };
                self.stamp(blocks, cx, cz, gx, y0 + h, gz, id, true);
            }
            // roof: overhang layer of autumn leaves above the room
            if dx.abs() <= 2 || dz == 0 {
                self.stamp(blocks, cx, cz, gx, y0 + 4, gz, AUTUMN_LEAVES, true);
            }
        }}
        for dz in -3..=3i32 { for dx in -4..=4i32 {
            if dx.abs() == 4 && dz.abs() == 3 { continue; }
            self.stamp(blocks, cx, cz, wx + dx, y0 + 5, wz + dz, OAK_PLANKS, true);
        }}
        self.stamp(blocks, cx, cz, wx, y0 + 6, wz, AUTUMN_LEAVES, true);
        self.stamp(blocks, cx, cz, wx - 2, y0 + 1, wz - 1, CHEST, true);
        self.stamp(blocks, cx, cz, wx + 2, y0 + 1, wz - 1, CRAFTING_TABLE, true);
        self.stamp(blocks, cx, cz, wx + 2, y0 + 1, wz + 1, FURNACE, true);
        self.stamp(blocks, cx, cz, wx - 1, y0 + 1, wz + 1, TORCH, true);
        // porch lantern posts
        self.stamp(blocks, cx, cz, wx - 2, y0 + 1, wz + 3, OAK_FENCE, true);
        self.stamp(blocks, cx, cz, wx - 2, y0 + 2, wz + 3, TORCH, true);
        self.stamp(blocks, cx, cz, wx + 2, y0 + 1, wz + 3, OAK_FENCE, true);
        self.stamp(blocks, cx, cz, wx + 2, y0 + 2, wz + 3, TORCH, true);
    }

    /// Giant mushroom hut site in mushroom fields.
    pub fn mushroom_hut_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(17000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * MUSHROOM_HUT_CELL + 28 + ((hv % 160) as i32);
        let wz = gz * MUSHROOM_HUT_CELL + 28 + (((hv >> 8) % 160) as i32);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -5..=5i32 { for dx in -5..=5i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if c.biome != Biome::MushroomFields || c.height <= SEA_LEVEL + 1 || c.height > WORLD_HEIGHT as i32 - 14 { return None; }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 5 { return None; }
        Some((wx, wz, hi))
    }

    fn build_mushroom_hut(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        for dz in -5..=5i32 { for dx in -5..=5i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 {
                self.stamp(blocks, cx, cz, gx, y, gz, MYCELIUM, true);
            }
            for y in 1..=7 { self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true); }
        }}
        // floor and stem walls in a circle of radius 4
        for dz in -4..=4i32 { for dx in -4..=4i32 {
            let d2 = dx * dx + dz * dz;
            if d2 > 16 { continue; }
            let (gx, gz) = (wx + dx, wz + dz);
            self.stamp(blocks, cx, cz, gx, y0, gz, MYCELIUM, true);
            if d2 >= 9 {
                let door = (dx == 0 && dz == 3) || (dx == 0 && dz == 4);
                for h in 1..=4 {
                    let id = if door && h <= 2 { AIR } else { MUSHROOM_STEM };
                    self.stamp(blocks, cx, cz, gx, y0 + h, gz, id, true);
                }
            }
        }}
        // red cap dome with pale spots
        for dz in -5..=5i32 { for dx in -5..=5i32 {
            let d2 = dx * dx + dz * dz;
            if d2 > 25 { continue; }
            let (gx, gz) = (wx + dx, wz + dz);
            let cap = if hash3(gx, 7, gz, self.seed.wrapping_add(17001)) % 9 == 0 { WOOL_WHITE } else { MUSHROOM_CAP_RED };
            self.stamp(blocks, cx, cz, gx, y0 + 5, gz, cap, true);
            if d2 <= 16 {
                self.stamp(blocks, cx, cz, gx, y0 + 6, gz, cap, true);
            }
            if d2 <= 5 {
                self.stamp(blocks, cx, cz, gx, y0 + 7, gz, MUSHROOM_CAP_RED, true);
            }
        }}
        self.stamp(blocks, cx, cz, wx, y0 + 8, wz, MUSHROOM_CAP_RED, true);
        // interior: chest, brown cap table, torch
        self.stamp(blocks, cx, cz, wx - 2, y0 + 1, wz - 1, CHEST, true);
        self.stamp(blocks, cx, cz, wx + 1, y0 + 1, wz - 2, MUSHROOM_CAP_BROWN, true);
        self.stamp(blocks, cx, cz, wx + 2, y0 + 1, wz + 1, TORCH, true);
        // porch path
        for z in 5..=7i32 {
            let c = self.column_info(wx, wz + z);
            self.stamp(blocks, cx, cz, wx, c.height, wz + z, MYCELIUM, true);
        }
    }

    /// Bandit camp site on dry forest/plains/savanna/autumn ground.
    pub fn bandit_camp_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(18000));
        if (hv >> 24) % 2 != 0 { return None; }
        let wx = gx * BANDIT_CAMP_CELL + 32 + ((hv % 128) as i32);
        let wz = gz * BANDIT_CAMP_CELL + 32 + (((hv >> 8) % 128) as i32);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -8..=8i32 { for dx in -8..=8i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if !matches!(c.biome, Biome::Plains | Biome::Forest | Biome::Savanna | Biome::AutumnForest | Biome::FlowerMeadow)
                || c.height <= SEA_LEVEL + 1
                || c.height > WORLD_HEIGHT as i32 - 16
            {
                return None;
            }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 5 { return None; }
        Some((wx, wz, hi))
    }

    fn build_bandit_camp(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        // flatten the camp floor with dirt/grass stubs
        for dz in -6..=6i32 { for dx in -6..=6i32 {
            if dx * dx + dz * dz > 36 { continue; }
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 { self.stamp(blocks, cx, cz, gx, y, gz, DIRT, true); }
            for y in 1..=4 { self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true); }
            self.stamp(blocks, cx, cz, gx, y0, gz, GRASS, true);
        }}
        // central fire pit: cobble ring, log and torch (campfire)
        for (dx, dz) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
            self.stamp(blocks, cx, cz, wx + dx, y0, wz + dz, COBBLE, true);
        }
        self.stamp(blocks, cx, cz, wx, y0, wz, OAK_LOG, true);
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz, TORCH, true);
        // two wool tents (3x3 with stepped roofs) and one smaller one
        let tents: [(i32, i32, u8); 3] = [(-5, -4, WOOL_RED), (4, -3, WOOL_WHITE), (3, 4, WOOL_ORANGE)];
        for &(tx, tz, wool) in &tents {
            let (bx, bz) = (wx + tx, wz + tz);
            for dz in 0..3i32 { for dx in 0..3i32 {
                for h in 1..=2 {
                    let wall = dx == 0 || dx == 2 || dz == 0 || dz == 2;
                    let door = dz == 2 && dx == 1 && h <= 2;
                    if wall && !door {
                        self.stamp(blocks, cx, cz, bx + dx, y0 + h, bz + dz, wool, true);
                    }
                }
                self.stamp(blocks, cx, cz, bx + dx, y0 + 3, bz + dz, if dx == 1 && dz == 1 { OAK_LOG } else { wool }, true);
                if dx == 1 && dz == 1 {
                    self.stamp(blocks, cx, cz, bx + dx, y0 + 4, bz + dz, wool, true);
                }
            }}
            self.stamp(blocks, cx, cz, bx + 1, y0 + 1, bz + 1, TORCH, true);
        }
        // crate stack and loot chest
        self.stamp(blocks, cx, cz, wx - 2, y0 + 1, wz + 1, BARREL, true);
        self.stamp(blocks, cx, cz, wx - 2, y0 + 2, wz + 1, BARREL, true);
        self.stamp(blocks, cx, cz, wx + 2, y0 + 1, wz - 1, CHEST, true);
        // palisade posts along the south edge with a gap
        for dx in -6..=6i32 {
            if dx == 0 || dx == -1 { continue; }
            let (gx, gz) = (wx + dx, wz + 6);
            self.stamp(blocks, cx, cz, gx, y0 + 1, gz, OAK_FENCE, true);
            self.stamp(blocks, cx, cz, gx, y0 + 2, gz, OAK_FENCE, true);
        }
        for dz in -6..=6i32 {
            for dx in [-6i32, 6] {
                if dx == 6 && dz > 2 { continue; }
                self.stamp(blocks, cx, cz, wx + dx, y0 + 1, wz + dz, OAK_FENCE, true);
            }
        }
    }

    /// Crystal shrine site on a crystal field.
    pub fn crystal_shrine_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(19000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * CRYSTAL_SHRINE_CELL + 32 + ((hv % 160) as i32);
        let wz = gz * CRYSTAL_SHRINE_CELL + 32 + (((hv >> 8) % 160) as i32);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -4..=4i32 { for dx in -4..=4i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if c.biome != Biome::CrystalFields || c.height <= SEA_LEVEL + 1 || c.height > WORLD_HEIGHT as i32 - 14 { return None; }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 6 { return None; }
        Some((wx, wz, hi))
    }

    fn build_crystal_shrine(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        for dz in -3..=3i32 { for dx in -3..=3i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 { self.stamp(blocks, cx, cz, gx, y, gz, STONE, true); }
            for y in 1..=8 { self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true); }
            let floor = if dx.abs() <= 2 && dz.abs() <= 2 {
                if dx.abs() == 2 || dz.abs() == 2 { GEODE_SHELL } else { GEODE_SHELL }
            } else {
                STONE_BRICKS
            };
            self.stamp(blocks, cx, cz, gx, y0, gz, floor, true);
        }}
        for (dx, dz) in [(-2i32, -2i32), (2, -2), (-2, 2), (2, 2)] {
            self.stamp(blocks, cx, cz, wx + dx, y0 + 1, wz + dz, GEODE_SHELL, true);
            for y in 2..=4 { self.stamp(blocks, cx, cz, wx + dx, y0 + y, wz + dz, AMETHYST_BLOCK, true); }
            self.stamp(blocks, cx, cz, wx + dx, y0 + 5, wz + dz, SEA_LANTERN, true);
        }
        // central altar and a tall crystal spire behind it
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz, GEODE_SHELL, true);
        self.stamp(blocks, cx, cz, wx, y0 + 2, wz, AMETHYST_BLOCK, true);
        self.stamp(blocks, cx, cz, wx, y0 + 3, wz, SEA_LANTERN, true);
        for y in 1..=4 { self.stamp(blocks, cx, cz, wx, y0 + y, wz - 2, AMETHYST_BLOCK, true); }
        self.stamp(blocks, cx, cz, wx, y0 + 5, wz - 2, SEA_LANTERN, true);
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz + 2, CHEST, true);
    }

    /// Frozen chapel site on a glacier.
    pub fn glacier_chapel_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(20000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * GLACIER_CHAPEL_CELL + 32 + ((hv % 160) as i32);
        let wz = gz * GLACIER_CHAPEL_CELL + 32 + (((hv >> 8) % 160) as i32);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -4..=4i32 { for dx in -4..=4i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if c.biome != Biome::Glacier || c.height <= SEA_LEVEL + 1 || c.height > WORLD_HEIGHT as i32 - 16 { return None; }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 5 { return None; }
        Some((wx, wz, hi))
    }

    fn build_glacier_chapel(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        for dz in -3..=3i32 { for dx in -3..=3i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 { self.stamp(blocks, cx, cz, gx, y, gz, SNOW, true); }
            for y in 1..=7 { self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true); }
            self.stamp(blocks, cx, cz, gx, y0, gz, if dx.abs() <= 2 && dz.abs() <= 2 { ICE } else { SNOW }, true);
        }}
        // 5x5 ice walls with snow corners, glass windows and a door on +Z
        for dz in -2..=2i32 { for dx in -2..=2i32 {
            let edge = dx.abs() == 2 || dz.abs() == 2;
            let corner = dx.abs() == 2 && dz.abs() == 2;
            let door = dx == 0 && dz == 2;
            let window = !corner && !door && ((dx == 0 && dz.abs() == 2) || (dz == 0 && dx.abs() == 2));
            let (gx, gz) = (wx + dx, wz + dz);
            for h in 1..=3 {
                let id = if !edge {
                    AIR
                } else if corner {
                    SNOW
                } else if door && h <= 2 {
                    AIR
                } else if window && h == 2 {
                    GLASS
                } else {
                    ICE
                };
                self.stamp(blocks, cx, cz, gx, y0 + h, gz, id, true);
            }
            self.stamp(blocks, cx, cz, gx, y0 + 4, gz, if edge { SNOW } else { ICE }, true);
        }}
        // stepped roof + ice cross spire
        for dz in -1..=1i32 { for dx in -1..=1i32 {
            self.stamp(blocks, cx, cz, wx + dx, y0 + 5, wz + dz, SNOW, true);
        }}
        self.stamp(blocks, cx, cz, wx, y0 + 6, wz, ICE, true);
        for y in 7..=8 { self.stamp(blocks, cx, cz, wx, y0 + y, wz, ICE, true); }
        self.stamp(blocks, cx, cz, wx + 1, y0 + 7, wz, ICE, true);
        self.stamp(blocks, cx, cz, wx - 1, y0 + 7, wz, ICE, true);
        self.stamp(blocks, cx, cz, wx, y0 + 7, wz + 1, ICE, true);
        self.stamp(blocks, cx, cz, wx, y0 + 7, wz - 1, ICE, true);
        // interior: chest, sea lantern and a snow altar
        self.stamp(blocks, cx, cz, wx - 1, y0 + 1, wz - 1, CHEST, true);
        self.stamp(blocks, cx, cz, wx + 1, y0 + 1, wz + 1, SEA_LANTERN, true);
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz - 1, SNOW, true);
    }

    /// Standing stones site on a moor.
    pub fn moor_stones_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(21000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * MOOR_STONES_CELL + 24 + ((hv % 144) as i32);
        let wz = gz * MOOR_STONES_CELL + 24 + (((hv >> 8) % 144) as i32);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -5..=5i32 { for dx in -5..=5i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if c.biome != Biome::Moor || c.height <= SEA_LEVEL + 1 || c.height > WORLD_HEIGHT as i32 - 14 { return None; }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 5 { return None; }
        Some((wx, wz, hi))
    }

    fn build_moor_stones(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        let sd = self.seed.wrapping_add(21010);
        let stone = |x: i32, dy: i32, z: i32| -> u8 {
            if hash3(x, dy, z, sd) % 100 < 35 { MOSSY_COBBLE } else { COBBLE }
        };
        for dz in -5..=5i32 { for dx in -5..=5i32 {
            if dx * dx + dz * dz > 30 { continue; }
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 { self.stamp(blocks, cx, cz, gx, y, gz, DIRT, true); }
            for y in 1..=7 { self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true); }
            self.stamp(blocks, cx, cz, gx, y0, gz, GRASS, true);
        }}
        // ring of dolmens: pairs of upright stones capped by a lintel
        for k in 0..5i32 {
            let ang = k as f32 * std::f32::consts::TAU / 5.0 + 0.4;
            let (ca, sa) = (ang.cos(), ang.sin());
            for side in [-1.0f32, 1.0f32] {
                let x = wx + (ca * 4.0 - side * sa).round() as i32;
                let z = wz + (sa * 4.0 + side * ca).round() as i32;
                for dy in 1..=3 {
                    self.stamp(blocks, cx, cz, x, y0 + dy, z, stone(x, y0 + dy, z), true);
                }
            }
            for tangent in [-1.0f32, 0.0f32, 1.0f32] {
                let x = wx + (ca * 4.0 - tangent * sa).round() as i32;
                let z = wz + (sa * 4.0 + tangent * ca).round() as i32;
                self.stamp(blocks, cx, cz, x, y0 + 4, z, stone(x, y0 + 4, z), true);
            }
        }
        // central altar stone with table and torch, and a cache chest
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz, MOSSY_COBBLE, true);
        self.stamp(blocks, cx, cz, wx, y0 + 2, wz, TABLE, true);
        self.stamp(blocks, cx, cz, wx, y0 + 3, wz, TORCH, true);
        self.stamp(blocks, cx, cz, wx + 2, y0 + 1, wz + 1, CHEST, true);
        // a lone tall monolith outside the ring
        let mx = wx + 5;
        let mz = wz - 2;
        let mtop = self.column_info(mx, mz).height.max(y0);
        for dy in 1..=6 {
            self.stamp(blocks, cx, cz, mx, mtop + dy, mz, stone(mx, mtop + dy, mz), true);
        }
        self.stamp(blocks, cx, cz, wx + 2, y0 + 1, wz - 2, BLUE_FLOWER, true);
    }

    /// Windmill site on open temperate plains, meadows, moors or birch groves.
    pub fn windmill_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(23000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * WINDMILL_CELL + 32 + ((hv % 160) as i32);
        let wz = gz * WINDMILL_CELL + 32 + (((hv >> 8) % 160) as i32);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -4..=4i32 { for dx in -4..=4i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if !matches!(c.biome, Biome::Plains | Biome::FlowerMeadow | Biome::Moor | Biome::BirchGrove)
                || c.height <= SEA_LEVEL + 1
                || c.height > WORLD_HEIGHT as i32 - 24
            {
                return None;
            }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 5 { return None; }
        if self.near_village(wx, wz, 26) { return None; }
        Some((wx, wz, hi))
    }

    fn build_windmill(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        for dz in -3..=3i32 { for dx in -3..=3i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 { self.stamp(blocks, cx, cz, gx, y, gz, COBBLE, true); }
            for y in 1..=18 { self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true); }
            self.stamp(blocks, cx, cz, gx, y0, gz, if dx.abs() <= 2 && dz.abs() <= 2 { COBBLE } else { GRASS }, true);
        }}
        let height = 10;
        for h in 1..=height {
            for dz in -2..=2i32 { for dx in -2..=2i32 {
                let edge = dx.abs() == 2 || dz.abs() == 2;
                if !edge { continue; }
                let corner = dx.abs() == 2 && dz.abs() == 2;
                let door = dz == 2 && dx == 0 && h <= 2;
                let window = !corner && !door && (h == 4 || h == 7) && ((dx == 0 && dz.abs() == 2) || (dz == 0 && dx.abs() == 2));
                let id = if corner {
                    OAK_LOG
                } else if door {
                    AIR
                } else if window {
                    GLASS
                } else if h <= 2 {
                    if hash3(wx + dx, y0 + h, wz + dz, self.seed.wrapping_add(23010)) % 3 == 0 { MOSSY_COBBLE } else { COBBLE }
                } else {
                    OAK_PLANKS
                };
                self.stamp(blocks, cx, cz, wx + dx, y0 + h, wz + dz, id, true);
            }}
        }
        for dz in -2..=2i32 { for dx in -2..=2i32 {
            self.stamp(blocks, cx, cz, wx + dx, y0 + height, wz + dz, OAK_PLANKS, true);
        }}
        for (dx, dz) in [(-2i32, -2i32), (2, -2), (-2, 2), (2, 2)] {
            self.stamp(blocks, cx, cz, wx + dx, y0 + height + 1, wz + dz, OAK_FENCE, true);
        }
        // hub and four lattice sails on the +Z face
        let hy = y0 + height + 1;
        let hz = wz + 3;
        self.stamp(blocks, cx, cz, wx, hy, hz, OAK_LOG, true);
        self.stamp(blocks, cx, cz, wx, hy, wz + 2, OAK_LOG, true);
        for k in 1..=5i32 {
            let arm = if k % 2 == 0 { WOOL_WHITE } else { OAK_FENCE };
            self.stamp(blocks, cx, cz, wx + k, hy, hz, arm, true);
            self.stamp(blocks, cx, cz, wx - k, hy, hz, arm, true);
            self.stamp(blocks, cx, cz, wx, hy + k, hz, arm, true);
            if hy - k > y0 + 2 {
                self.stamp(blocks, cx, cz, wx, hy - k, hz, arm, true);
            }
            if k <= 4 {
                self.stamp(blocks, cx, cz, wx + k, hy + 1, hz, WOOL_WHITE, true);
                self.stamp(blocks, cx, cz, wx - k, hy + 1, hz, WOOL_WHITE, true);
                self.stamp(blocks, cx, cz, wx + 1, hy + k, hz, WOOL_WHITE, true);
                self.stamp(blocks, cx, cz, wx - 1, hy + k, hz, WOOL_WHITE, true);
            }
        }
        self.stamp(blocks, cx, cz, wx - 1, y0 + 1, wz - 1, CHEST, true);
        self.stamp(blocks, cx, cz, wx + 1, y0 + 1, wz - 1, CRAFTING_TABLE, true);
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz - 1, FURNACE, true);
        self.stamp(blocks, cx, cz, wx, y0 + 2, wz - 1, TORCH, true);
    }

    /// Desert oasis site in a dry flat patch.
    pub fn oasis_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(25000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * OASIS_CELL + 28 + ((hv % 160) as i32);
        let wz = gz * OASIS_CELL + 28 + (((hv >> 8) % 160) as i32);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -6..=6i32 { for dx in -6..=6i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if c.biome != Biome::Desert || c.height <= SEA_LEVEL + 2 || c.height > WORLD_HEIGHT as i32 - 16 { return None; }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 6 { return None; }
        if self.near_village(wx, wz, 26) { return None; }
        Some((wx, wz, hi))
    }

    fn build_oasis(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        for dz in -6..=6i32 { for dx in -6..=6i32 {
            if dx * dx + dz * dz > 36 { continue; }
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 { self.stamp(blocks, cx, cz, gx, y, gz, SAND, true); }
            for y in 1..=9 { self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true); }
            self.stamp(blocks, cx, cz, gx, y0, gz, SANDSTONE, true);
        }}
        for dz in -5..=5i32 { for dx in -5..=5i32 {
            let d2 = dx * dx + dz * dz;
            if d2 > 25 { continue; }
            let (gx, gz) = (wx + dx, wz + dz);
            if d2 <= 7 {
                self.stamp(blocks, cx, cz, gx, y0, gz, WATER, true);
                self.stamp(blocks, cx, cz, gx, y0 - 1, gz, if d2 <= 2 { GRAVEL } else { SAND }, true);
                self.stamp(blocks, cx, cz, gx, y0 - 2, gz, SANDSTONE, true);
            } else if d2 <= 16 {
                self.stamp(blocks, cx, cz, gx, y0, gz, if hash3(gx, y0, gz, self.seed.wrapping_add(25010)) % 4 == 0 { GRASS } else { SAND }, true);
                self.stamp(blocks, cx, cz, gx, y0 + 1, gz, AIR, true);
                if hash3(gx, y0 + 1, gz, self.seed.wrapping_add(25011)) % 9 == 0 {
                    self.stamp(blocks, cx, cz, gx, y0 + 1, gz, if hash3(gx, 1, gz, self.seed.wrapping_add(25012)) % 2 == 0 { DEAD_BUSH } else { TALL_GRASS }, false);
                }
            } else {
                self.stamp(blocks, cx, cz, gx, y0, gz, SAND, true);
            }
        }}
        for &(ox, oz, th) in &[(-4i32, -3i32, 5i32), (4, 2, 4), (-2, 4, 4)] {
            let tx = wx + ox;
            let tz = wz + oz;
            let cy = y0 + 1;
            for y in 0..th { self.stamp(blocks, cx, cz, tx, cy + y, tz, JUNGLE_LOG, true); }
            let top = cy + th;
            for &(dx, dz) in &[(0i32, 0i32), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                self.stamp(blocks, cx, cz, tx + dx, top, tz + dz, JUNGLE_LEAVES, false);
            }
            for &(dx, dz) in &[(1i32, 1i32), (-1, 1), (1, -1), (-1, -1)] {
                if hash3(tx + dx, top, tz + dz, self.seed.wrapping_add(25013)) % 2 == 0 {
                    self.stamp(blocks, cx, cz, tx + dx, top, tz + dz, JUNGLE_LEAVES, false);
                }
            }
            self.stamp(blocks, cx, cz, tx + 2, top - 1, tz, JUNGLE_LEAVES, false);
            self.stamp(blocks, cx, cz, tx - 2, top - 1, tz, JUNGLE_LEAVES, false);
            self.stamp(blocks, cx, cz, tx, top - 1, tz + 2, JUNGLE_LEAVES, false);
            self.stamp(blocks, cx, cz, tx, top - 1, tz - 2, JUNGLE_LEAVES, false);
        }
        self.stamp(blocks, cx, cz, wx + 5, y0 + 1, wz - 3, CHEST, true);
        let (kx, kz) = (wx - 5, wz + 4);
        for y in 1..=3 { self.stamp(blocks, cx, cz, kx, y0 + y, kz, CACTUS, false); }
    }

    /// Coastal lighthouse site: dry shore within a short walk of open ocean.
    pub fn lighthouse_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(24000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * LIGHTHOUSE_CELL + 48 + ((hv % 224) as i32);
        let wz = gz * LIGHTHOUSE_CELL + 48 + (((hv >> 8) % 224) as i32);
        let c = self.column_info(wx, wz);
        if matches!(c.biome, Biome::Ocean | Biome::FrozenOcean)
            || c.height < SEA_LEVEL
            || c.height > SEA_LEVEL + 8
            || c.height > WORLD_HEIGHT as i32 - 24
        {
            return None;
        }
        let dirs = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)];
        let mut coast = false;
        for &(dx, dz) in dirs.iter() {
            let mut sea = 0;
            for step in 4..=12i32 {
                let cc = self.column_info(wx + dx * step, wz + dz * step);
                if matches!(cc.biome, Biome::Ocean | Biome::FrozenOcean) && cc.height <= SEA_LEVEL - 2 {
                    sea += 1;
                }
            }
            if sea >= 4 {
                coast = true;
                break;
            }
        }
        if !coast { return None; }
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -3..=3i32 { for dx in -3..=3i32 {
            let cc = self.column_info(wx + dx, wz + dz);
            if cc.height <= SEA_LEVEL - 2 || cc.height > SEA_LEVEL + 10 { return None; }
            lo = lo.min(cc.height);
            hi = hi.max(cc.height);
        }}
        if hi - lo > 5 { return None; }
        if self.near_monument(wx, wz, 6) || self.near_village(wx, wz, 26) { return None; }
        Some((wx, wz, hi))
    }

    fn build_lighthouse(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        for dz in -4..=4i32 { for dx in -4..=4i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 {
                self.stamp(blocks, cx, cz, gx, y, gz, if g <= SEA_LEVEL && y <= SEA_LEVEL + 1 { SAND } else { COBBLE }, true);
            }
            for y in 1..=18 { self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true); }
            self.stamp(blocks, cx, cz, gx, y0, gz, if dx.abs() <= 2 && dz.abs() <= 2 { COBBLE } else { SAND }, true);
        }}
        let height = 14;
        for h in 1..=height {
            for dz in -2..=2i32 { for dx in -2..=2i32 {
                let edge = dx.abs() == 2 || dz.abs() == 2;
                if !edge { continue; }
                let corner = dx.abs() == 2 && dz.abs() == 2;
                let door = dz == 2 && dx == 0 && h <= 2;
                let window = !corner && !door && (h == 5 || h == 9) && ((dx == 0 && dz.abs() == 2) || (dz == 0 && dx.abs() == 2));
                let id = if door {
                    AIR
                } else if corner {
                    STONE_BRICKS
                } else if window {
                    GLASS
                } else if (h / 2) % 2 == 0 {
                    BRICKS
                } else {
                    STONE_BRICKS
                };
                self.stamp(blocks, cx, cz, wx + dx, y0 + h, wz + dz, id, true);
            }}
        }
        for dz in -3..=3i32 { for dx in -3..=3i32 {
            let inner = dx.abs() <= 2 && dz.abs() <= 2;
            self.stamp(blocks, cx, cz, wx + dx, y0 + height, wz + dz, if inner { STONE_BRICKS } else { OAK_PLANKS }, true);
        }}
        for dz in -2..=2i32 { for dx in -2..=2i32 {
            let edge = dx.abs() == 2 || dz.abs() == 2;
            if !edge { continue; }
            if dx.abs() == 2 && dz.abs() == 2 {
                self.stamp(blocks, cx, cz, wx + dx, y0 + height + 1, wz + dz, OAK_FENCE, true);
            } else {
                self.stamp(blocks, cx, cz, wx + dx, y0 + height + 1, wz + dz, GLASS, true);
                self.stamp(blocks, cx, cz, wx + dx, y0 + height + 2, wz + dz, GLASS, true);
            }
        }}
        self.stamp(blocks, cx, cz, wx, y0 + height + 1, wz, SEA_LANTERN, true);
        self.stamp(blocks, cx, cz, wx, y0 + height + 2, wz, SEA_LANTERN, true);
        for dz in -2..=2i32 { for dx in -2..=2i32 {
            if dx.abs() == 2 && dz.abs() == 2 { continue; }
            self.stamp(blocks, cx, cz, wx + dx, y0 + height + 3, wz + dz, BRICKS, true);
        }}
        self.stamp(blocks, cx, cz, wx, y0 + height + 4, wz, SEA_LANTERN, true);
        self.stamp(blocks, cx, cz, wx - 1, y0 + 1, wz - 1, CHEST, true);
        self.stamp(blocks, cx, cz, wx + 1, y0 + 1, wz - 1, CHEST, true);
        self.stamp(blocks, cx, cz, wx, y0 + 3, wz - 1, TORCH, true);
    }

    /// Fishing pier site: beach/shore next to open water in a cardinal direction.
    /// Returns (center x, center z, direction index, ground height).
    pub fn pier_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(26000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * PIER_CELL + 24 + ((hv % 144) as i32);
        let wz = gz * PIER_CELL + 24 + (((hv >> 8) % 144) as i32);
        let c = self.column_info(wx, wz);
        if !matches!(c.biome, Biome::Beach | Biome::Plains | Biome::BirchGrove | Biome::Moor)
            || c.height < SEA_LEVEL
            || c.height > SEA_LEVEL + 3
        {
            return None;
        }
        let dirs = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)];
        let mut chosen: Option<usize> = None;
        for (di, &(dx, dz)) in dirs.iter().enumerate() {
            let mut sea = 0;
            for step in 4..=12i32 {
                let cc = self.column_info(wx + dx * step, wz + dz * step);
                if matches!(cc.biome, Biome::Ocean | Biome::FrozenOcean) && cc.height <= SEA_LEVEL - 2 {
                    sea += 1;
                }
            }
            if sea >= 5 {
                chosen = Some(di);
                break;
            }
        }
        let di = chosen?;
        let (dx, dz) = dirs[di];
        for side in -1..=1i32 {
            let sx = if dx != 0 { 0 } else { side };
            let sz = if dz != 0 { 0 } else { side };
            let near = self.column_info(wx + sx, wz + sz);
            if near.height < SEA_LEVEL - 1 { return None; }
            let far = self.column_info(wx + dx * 11 + sx, wz + dz * 11 + sz);
            if far.height > SEA_LEVEL - 1 { return None; }
        }
        if self.near_monument(wx + dx * 5, wz + dz * 5, 8) || self.near_village(wx, wz, 18) {
            return None;
        }
        Some((wx, wz, di as i32, c.height))
    }

    fn build_pier(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, di: i32, gy: i32) {
        let dirs = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)];
        let (dx, dz) = dirs[(di.rem_euclid(4)) as usize];
        let (px, pz) = if dx != 0 { (0i32, 1i32) } else { (1i32, 0i32) };
        let deck_y = SEA_LEVEL + 1;
        for step in -1..=12i32 {
            for side in -1..=1i32 {
                let x = wx + dx * step + px * side;
                let z = wz + dz * step + pz * side;
                for y in deck_y..=(deck_y + 3) { self.stamp(blocks, cx, cz, x, y, z, AIR, true); }
                self.stamp(blocks, cx, cz, x, deck_y, z, OAK_PLANKS, true);
                if step >= 4 && step % 2 == 0 && side == 0 {
                    let g = self.column_info(x, z).height;
                    for y in (g + 1)..deck_y { self.stamp(blocks, cx, cz, x, y, z, OAK_LOG, true); }
                }
            }
        }
        let ex = wx + dx * 12;
        let ez = wz + dz * 12;
        for a in -2..=2i32 { for b in -2..=2i32 {
            let x = ex + px * a + dx * b;
            let z = ez + pz * a + dz * b;
            for y in (deck_y + 1)..=(deck_y + 3) { self.stamp(blocks, cx, cz, x, y, z, AIR, true); }
            self.stamp(blocks, cx, cz, x, deck_y, z, OAK_PLANKS, true);
            if b == 2 && (a == -2 || a == 2) {
                self.stamp(blocks, cx, cz, x, deck_y + 1, z, OAK_FENCE, true);
                self.stamp(blocks, cx, cz, x, deck_y + 2, z, TORCH, true);
            }
        }}
        self.stamp(blocks, cx, cz, ex, deck_y + 1, ez, CHEST, true);
        self.stamp(blocks, cx, cz, ex + px, deck_y + 1, ez + pz, BARREL, true);
        self.stamp(blocks, cx, cz, ex + dx, deck_y + 1, ez + dz, BARREL, true);
        for side in [-1i32, 1] {
            let x = wx - dx + px * side * 2;
            let z = wz - dz + pz * side * 2;
            self.stamp(blocks, cx, cz, x, deck_y + 1, z, OAK_FENCE, true);
            self.stamp(blocks, cx, cz, x, deck_y + 2, z, TORCH, true);
        }
        let _ = gy;
    }

    /// Birch lodge site in a birch grove.
    pub fn birch_lodge_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(22000));
        if (hv >> 24) % 3 != 0 { return None; }
        let wx = gx * BIRCH_LODGE_CELL + 32 + ((hv % 160) as i32);
        let wz = gz * BIRCH_LODGE_CELL + 32 + (((hv >> 8) % 160) as i32);
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for dz in -4..=4i32 { for dx in -4..=4i32 {
            let c = self.column_info(wx + dx, wz + dz);
            if c.biome != Biome::BirchGrove || c.height <= SEA_LEVEL + 1 || c.height > WORLD_HEIGHT as i32 - 14 { return None; }
            lo = lo.min(c.height);
            hi = hi.max(c.height);
        }}
        if hi - lo > 5 { return None; }
        Some((wx, wz, hi))
    }

    fn build_birch_lodge(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, y0: i32) {
        for dz in -3..=3i32 { for dx in -4..=4i32 {
            let (gx, gz) = (wx + dx, wz + dz);
            let g = self.column_info(gx, gz).height;
            for y in (g + 1)..=y0 { self.stamp(blocks, cx, cz, gx, y, gz, DIRT, true); }
            self.stamp(blocks, cx, cz, gx, y0, gz, if dx.abs() <= 3 && dz.abs() <= 2 { OAK_PLANKS } else { GRASS }, true);
            for y in 1..=5 { self.stamp(blocks, cx, cz, gx, y0 + y, gz, AIR, true); }
        }}
        for dz in -2..=2i32 { for dx in -3..=3i32 {
            let edge = dx.abs() == 3 || dz.abs() == 2;
            let corner = dx.abs() == 3 && dz.abs() == 2;
            let door = dx == 0 && dz == 2;
            let window = !corner && !door && ((dx == 0 && dz.abs() == 2) || (dz == 0 && dx.abs() == 3));
            let (gx, gz) = (wx + dx, wz + dz);
            for h in 1..=3 {
                let id = if !edge {
                    AIR
                } else if corner {
                    BIRCH_LOG
                } else if door && h <= 2 {
                    AIR
                } else if window && h == 2 {
                    GLASS
                } else {
                    OAK_PLANKS
                };
                self.stamp(blocks, cx, cz, gx, y0 + h, gz, id, true);
            }
        }}
        for dz in -3..=3i32 { for dx in -4..=4i32 {
            if dx.abs() == 4 && dz.abs() == 3 { continue; }
            let id = if (dx + dz).rem_euclid(2) == 0 { OAK_PLANKS } else { BIRCH_LEAVES };
            self.stamp(blocks, cx, cz, wx + dx, y0 + 4, wz + dz, id, true);
            if dx.abs() <= 2 && dz.abs() <= 1 {
                self.stamp(blocks, cx, cz, wx + dx, y0 + 5, wz + dz, BIRCH_LEAVES, true);
            }
        }}
        self.stamp(blocks, cx, cz, wx, y0 + 1, wz - 1, CHEST, true);
        self.stamp(blocks, cx, cz, wx - 2, y0 + 1, wz - 1, CRAFTING_TABLE, true);
        self.stamp(blocks, cx, cz, wx + 2, y0 + 1, wz - 1, FURNACE, true);
        self.stamp(blocks, cx, cz, wx - 1, y0 + 1, wz + 1, TORCH, true);
        self.stamp(blocks, cx, cz, wx - 2, y0 + 1, wz + 3, OAK_FENCE, true);
        self.stamp(blocks, cx, cz, wx - 2, y0 + 2, wz + 3, TORCH, true);
        self.stamp(blocks, cx, cz, wx + 2, y0 + 1, wz + 3, OAK_FENCE, true);
        self.stamp(blocks, cx, cz, wx + 2, y0 + 2, wz + 3, TORCH, true);
    }

    fn place_structures(&self, blocks: &mut [u8], cx: i32, cz: i32, x0: i32, z0: i32) {
        let s = self.seed;
        // wide padding: villages reach ~22 blocks out from their center
        let rx0 = (x0 - 24).div_euclid(REGION);
        let rx1 = (x0 + CHUNK_SIZE as i32 + 24).div_euclid(REGION);
        let rz0 = (z0 - 24).div_euclid(REGION);
        let rz1 = (z0 + CHUNK_SIZE as i32 + 24).div_euclid(REGION);
        for rz in rz0..=rz1 {
            for rx in rx0..=rx1 {
                let hv = hash2(rx, rz, s.wrapping_add(6000));
                let wx = rx * REGION + 24 + (hv % 96) as i32;
                let wz = rz * REGION + 24 + ((hv >> 8) % 96) as i32;
                let col = self.column_info(wx, wz);
                let kind = (hv >> 16) % 4;
                match col.biome {
                    Biome::Desert if kind < 3 => self.build_pyramid(blocks, cx, cz, wx, wz),
                    Biome::Plains | Biome::Savanna | Biome::Forest | Biome::Taiga if kind == 0 => {
                        self.build_tower(blocks, cx, cz, wx, wz)
                    }
                    _ => {}
                }
                // villages only touch chunks inside their ~22 block footprint
                if kind == 1
                    && wx + 22 >= x0
                    && wx - 22 < x0 + CHUNK_SIZE as i32
                    && wz + 22 >= z0
                    && wz - 22 < z0 + CHUNK_SIZE as i32
                {
                    if let Some((vx, vz, vhv)) = self.village_site(rx, rz) {
                        self.build_village(blocks, cx, cz, vx, vz, vhv);
                    }
                }
                // step C landmarks: jungle temples, igloos, outposts and sunken ships. They use
                // the spare region kinds (2/3) in biomes where no other structure claims them.
                let touches = |r: i32| {
                    wx + r >= x0 && wx - r < x0 + CHUNK_SIZE as i32 && wz + r >= z0 && wz - r < z0 + CHUNK_SIZE as i32
                };
                match col.biome {
                    Biome::Jungle if kind == 2 || kind == 3 => {
                        if touches(8) && self.temple_site(rx, rz).is_some() {
                            self.build_jungle_temple(blocks, cx, cz, wx, wz);
                        }
                    }
                    Biome::Snowy if kind == 2 || kind == 3 => {
                        if touches(5) && self.igloo_site(rx, rz).is_some() {
                            self.build_igloo(blocks, cx, cz, wx, wz);
                        }
                    }
                    Biome::Ocean if kind == 2 => {
                        if touches(12) {
                            if let Some((sx, sy, sz)) = self.shipwreck_site(rx, rz) {
                                self.build_shipwreck(blocks, cx, cz, sx, sy, sz);
                            }
                        }
                    }
                    Biome::Forest | Biome::Taiga | Biome::Plains | Biome::Savanna if kind == 3 => {
                        if touches(6) && self.outpost_site(rx, rz).is_some() {
                            self.build_outpost(blocks, cx, cz, wx, wz);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn region_center(&self, rx: i32, rz: i32) -> (i32, i32, u32, u32) {
        let hv = hash2(rx, rz, self.seed.wrapping_add(6000));
        let wx = rx * REGION + 24 + (hv % 96) as i32;
        let wz = rz * REGION + 24 + ((hv >> 8) % 96) as i32;
        (wx, wz, hv, (hv >> 16) % 4)
    }

    /// Jungle temple site: region kind 2/3 in dry jungle. Returns (center x, center z).
    pub fn temple_site(&self, rx: i32, rz: i32) -> Option<(i32, i32)> {
        let (wx, wz, _, kind) = self.region_center(rx, rz);
        if kind != 2 && kind != 3 {
            return None;
        }
        for &(dx, dz) in &[(0, 0), (-7, -7), (7, -7), (-7, 7), (7, 7), (0, 7), (0, -7), (7, 0), (-7, 0)] {
            let c = self.column_info(wx + dx, wz + dz);
            if c.biome != Biome::Jungle || c.height <= SEA_LEVEL + 2 || c.height > WORLD_HEIGHT as i32 - 24 {
                return None;
            }
        }
        Some((wx, wz))
    }

    /// Igloo site: region kind 2/3 in snowy plains. Returns (center x, center z).
    pub fn igloo_site(&self, rx: i32, rz: i32) -> Option<(i32, i32)> {
        let (wx, wz, _, kind) = self.region_center(rx, rz);
        if kind != 2 && kind != 3 {
            return None;
        }
        for &(dx, dz) in &[(0, 0), (-3, -3), (3, -3), (-3, 3), (3, 3)] {
            let c = self.column_info(wx + dx, wz + dz);
            if c.biome != Biome::Snowy || c.height <= SEA_LEVEL + 2 || c.height > WORLD_HEIGHT as i32 - 16 {
                return None;
            }
        }
        Some((wx, wz))
    }

    /// Outpost site: region kind 3 on dry forest/taiga/plains/savanna. Returns (center x, z).
    pub fn outpost_site(&self, rx: i32, rz: i32) -> Option<(i32, i32)> {
        let (wx, wz, _, kind) = self.region_center(rx, rz);
        if kind != 3 {
            return None;
        }
        for &(dx, dz) in &[(0, 0), (-5, -5), (5, -5), (-5, 5), (5, 5)] {
            let c = self.column_info(wx + dx, wz + dz);
            if !matches!(c.biome, Biome::Forest | Biome::Taiga | Biome::Plains | Biome::Savanna)
                || c.height <= SEA_LEVEL + 2
                || c.height > WORLD_HEIGHT as i32 - 28
            {
                return None;
            }
        }
        Some((wx, wz))
    }

    /// Sunken ship site: region kind 2 in the ocean at least 6 deep; the 11x5 hull footprint must
    /// stay in the ocean with a fairly even seabed. Returns (center x, seabed y, center z).
    pub fn shipwreck_site(&self, rx: i32, rz: i32) -> Option<(i32, i32, i32)> {
        let (wx, wz, _, kind) = self.region_center(rx, rz);
        if kind != 2 {
            return None;
        }
        let base = self.column_info(wx, wz);
        if base.biome != Biome::Ocean || base.height > SEA_LEVEL - 6 {
            return None;
        }
        for &(dx, dz) in &[(-5, 0), (5, 0), (-4, -1), (-4, 1), (4, -1), (4, 1), (-3, -2), (3, 2), (-3, 2), (3, -2), (0, -2), (0, 2)] {
            let c = self.column_info(wx + dx, wz + dz);
            if c.biome != Biome::Ocean || (c.height - base.height).abs() > 2 {
                return None;
            }
        }
        if self.near_monument(wx, wz, 6) {
            return None;
        }
        Some((wx, base.height, wz))
    }

    /// Village site for region cell (rx, rz): one region in four, on dry flat-ish plains or
    /// savanna. Returns (center x, center z, layout hash). Shared by chunk generation, tests
    /// and the MCR_VISIT=village debug hook.
    pub fn village_site(&self, rx: i32, rz: i32) -> Option<(i32, i32, u32)> {
        let hv = hash2(rx, rz, self.seed.wrapping_add(6000));
        if (hv >> 16) % 4 != 1 {
            return None;
        }
        let wx = rx * REGION + 24 + (hv % 96) as i32;
        let wz = rz * REGION + 24 + ((hv >> 8) % 96) as i32;
        for &(dx, dz) in &[(0, 0), (-20, -20), (20, -20), (-20, 20), (20, 20), (0, -20), (0, 20), (-20, 0), (20, 0)] {
            let c = self.column_info(wx + dx, wz + dz);
            if c.height <= SEA_LEVEL + 1 || c.height > WORLD_HEIGHT as i32 - 24 {
                return None;
            }
            if !matches!(
                c.biome,
                Biome::Plains
                    | Biome::Savanna
                    | Biome::Taiga
                    | Biome::Snowy
                    | Biome::Desert
                    | Biome::FlowerMeadow
                    | Biome::CherryGrove
                    | Biome::AutumnForest
                    | Biome::BirchGrove
                    | Biome::Moor
            ) {
                return None;
            }
        }
        Some((wx, wz, hv))
    }

    /// Doorstep positions (world x, z) just outside each village house door, in layout order.
    pub fn village_doorsteps(&self, wx: i32, wz: i32) -> Vec<(i32, i32)> {
        VILLAGE_HOUSES
            .iter()
            .map(|&(ox, oz, w, d, door)| {
                let (lx, lz) = match door {
                    0 => (-1, d / 2),
                    1 => (w, d / 2),
                    _ => (w / 2, d),
                };
                (wx + ox + lx, wz + oz + lz)
            })
            .collect()
    }

    /// Entire village layout is deterministic from (center, hash): roads, a roofed well, a tilled
    /// crop plot and five houses, each with a chest (loot is rolled when a chest is first opened).
    fn build_village(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, hv: u32) {
        let center_biome = self.column_info(wx, wz).biome;
        let savanna = matches!(center_biome, Biome::Savanna | Biome::Desert);
        let fixed_style: Option<u8> = match center_biome {
            Biome::Savanna => Some(1),
            Biome::Desert => Some(2),
            Biome::Taiga | Biome::Snowy => Some(3),
            _ => None,
        };
        let mut rng = Rng::new((hv as u64) ^ 0x56494c4c41474501);
        let path = GRAVEL;
        // central well: 3x3 cobble rim around a water source, four oak posts and a plank roof
        let gy = self.column_info(wx, wz).height;
        for dz in -1..=1i32 {
            for dx in -1..=1i32 {
                let id = if dx == 0 && dz == 0 { WATER } else { COBBLE };
                self.stamp(blocks, cx, cz, wx + dx, gy, wz + dz, id, true);
                self.stamp(blocks, cx, cz, wx + dx, gy + 1, wz + dz, AIR, true);
                self.stamp(blocks, cx, cz, wx + dx, gy + 2, wz + dz, AIR, true);
            }
        }
        self.stamp(blocks, cx, cz, wx, gy - 1, wz, COBBLE, true);
        for (dx, dz) in [(-1i32, -1i32), (1, -1), (-1, 1), (1, 1)] {
            for y in 1..=3 {
                self.stamp(blocks, cx, cz, wx + dx, gy + y, wz + dz, OAK_LOG, true);
            }
        }
        for dz in -1..=1i32 {
            for dx in -1..=1i32 {
                self.stamp(blocks, cx, cz, wx + dx, gy + 4, wz + dz, OAK_PLANKS, true);
            }
        }
        // quest board beside the well
        let (qbx, qbz) = (wx + 3, wz + 1);
        let qbh = self.column_info(qbx, qbz).height.max(gy);
        for y in (self.column_info(qbx, qbz).height + 1)..=qbh {
            self.stamp(blocks, cx, cz, qbx, y, qbz, COBBLE, true);
        }
        self.stamp(blocks, cx, cz, qbx, qbh + 1, qbz, QUEST_BOARD, true);
        self.stamp(blocks, cx, cz, qbx, qbh + 2, qbz, AIR, true);
        // cross roads, two blocks wide, following the ground
        for z in -17..=17i32 {
            if z.abs() > 2 {
                self.stamp_path(blocks, cx, cz, wx - 1, wz + z, path);
                self.stamp_path(blocks, cx, cz, wx, wz + z, path);
            }
        }
        for x in -17..=17i32 {
            if x.abs() > 2 {
                self.stamp_path(blocks, cx, cz, wx + x, wz - 1, path);
                self.stamp_path(blocks, cx, cz, wx + x, wz, path);
            }
        }
        self.build_farm(blocks, cx, cz, wx + 11, wz + 4, savanna);
        for &(ox, oz, w, d, door) in &VILLAGE_HOUSES {
            let style = fixed_style.unwrap_or_else(|| rng.int(2) as u8);
            self.build_house(blocks, cx, cz, wx + ox, wz + oz, w, d, door, style);
            let (dx, dz) = match door {
                0 => (0, d / 2),
                1 => (w - 1, d / 2),
                _ => (w / 2, d - 1),
            };
            // connector from the doorstep to the nearest road
            if door == 3 {
                let (px, pz) = (wx + ox + dx, wz + oz + d);
                self.village_path(blocks, cx, cz, px, pz, px, wz, path);
            } else {
                let px = if door == 0 { wx + ox - 1 } else { wx + ox + w };
                let pz = wz + oz + dz;
                self.village_path(blocks, cx, cz, px, pz, wx, pz, path);
            }
        }
    }

    /// Stamp a path block on the current surface if it is natural ground, clearing plants above.
    fn stamp_path(&self, blocks: &mut [u8], cx: i32, cz: i32, gx: i32, gz: i32, path: u8) {
        let lx = gx - cx * CHUNK_SIZE as i32;
        let lz = gz - cz * CHUNK_SIZE as i32;
        if !(0..CHUNK_SIZE as i32).contains(&lx) || !(0..CHUNK_SIZE as i32).contains(&lz) {
            return;
        }
        let col = self.column_info(gx, gz);
        if col.height <= SEA_LEVEL + 1 {
            return;
        }
        let y = col.height as usize;
        let i = chunk_idx(lx as usize, y, lz as usize);
        if matches!(blocks[i], GRASS | SAVANNA_GRASS | DIRT | PODZOL | SNOW | SAND | RED_SAND) {
            blocks[i] = path;
        }
        // clear plants and any tree standing on the path cell
        let mut yy = y + 1;
        while yy < (y + 9).min(WORLD_HEIGHT) {
            let j = chunk_idx(lx as usize, yy, lz as usize);
            let b = blocks[j];
            let wood_or_leaves = matches!(
                b,
                OAK_LOG | BIRCH_LOG | CHERRY_LOG | JUNGLE_LOG | OAK_LEAVES | BIRCH_LEAVES | CHERRY_LEAVES | JUNGLE_LEAVES | ACACIA_LEAVES
            );
            if wood_or_leaves || is_plant(b) {
                blocks[j] = AIR;
                yy += 1;
            } else {
                break;
            }
        }
    }

    fn village_path(&self, blocks: &mut [u8], cx: i32, cz: i32, x1: i32, z1: i32, x2: i32, z2: i32, path: u8) {
        let (mut x, mut z) = (x1, z1);
        loop {
            self.stamp_path(blocks, cx, cz, x, z, path);
            if x == x2 && z == z2 {
                break;
            }
            x += (x2 - x1).signum();
            z += (z2 - z1).signum();
        }
    }

    /// 5x5 tilled plot: farmland rows with a contained 1x3 water trench in the middle and crops.
    fn build_farm(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, savanna: bool) {
        let mut top = SEA_LEVEL;
        for lz in 0..5 {
            for lx in 0..5 {
                top = top.max(self.column_info(wx + lx, wz + lz).height);
            }
        }
        let fy = top;
        for lz in 0..5 {
            for lx in 0..5 {
                let (gx, gz) = (wx + lx, wz + lz);
                let g = self.column_info(gx, gz).height;
                for y in (g + 1)..=fy {
                    self.stamp(blocks, cx, cz, gx, y, gz, DIRT, true);
                }
                for y in (fy + 1)..=(fy + 3) {
                    self.stamp(blocks, cx, cz, gx, y, gz, AIR, true);
                }
                // the trench stops one block short of both ends so all four neighbours are solid
                let trench = lx == 2 && (1..=3).contains(&lz);
                self.stamp(blocks, cx, cz, gx, fy, gz, if trench { WATER } else { FARMLAND }, true);
                if !trench && lx != 2 && (lx + lz) % 2 == 0 {
                    let crop = if savanna { DRY_GRASS } else { DANDELION };
                    self.stamp(blocks, cx, cz, gx, fy + 1, gz, crop, false);
                }
            }
        }
    }

    /// Crystal caves (amethyst crystals + geode shell growths) and mushroom grottoes
    /// (glowing and cave mushrooms, moss, hanging stalactites) decorating cave spaces.
    fn place_underground_biomes(
        &self,
        blocks: &mut [u8],
        cx: i32,
        cz: i32,
        x0: i32,
        z0: i32,
        cols: &[(i32, Biome, f32); CHUNK_SIZE * CHUNK_SIZE],
        s: u32,
    ) {
        let _ = (cx, cz);
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let (col_h, _, _) = cols[lz * CHUNK_SIZE + lx];
                let wx = x0 + lx as i32;
                let wz = z0 + lz as i32;
                let zone = self.cave_biome_at(wx, 20, wz);
                if zone == 0 {
                    continue;
                }
                let ymax = (col_h - 4).min(44);
                let mut y = 8i32;
                while y <= ymax {
                    let i = chunk_idx(lx, y as usize, lz);
                    if blocks[i] != AIR {
                        y += 1;
                        continue;
                    }
                    let below = blocks[chunk_idx(lx, (y - 1) as usize, lz)];
                    let above = if y + 1 < WORLD_HEIGHT as i32 { blocks[chunk_idx(lx, (y + 1) as usize, lz)] } else { STONE };
                    let floor_solid = is_solid(below) && !is_liquid(below) && !is_plant(above);
                    let ceil_solid = is_solid(above) && !is_liquid(above);
                    let h = hash3(wx, y, wz, s.wrapping_add(7300));
                    if zone == 1 {
                        if floor_solid && h % 100 < 7 {
                            blocks[i] = AMETHYST_BLOCK;
                        } else if ceil_solid && h % 1000 < 12 {
                            blocks[i] = GEODE_SHELL;
                        }
                    } else {
                        if floor_solid && h % 100 < 12 {
                            blocks[i] = if h & 1 == 0 { GLOW_MUSHROOM } else { CAVE_MUSHROOM };
                        } else if floor_solid && h % 100 < 18 {
                            blocks[i] = CAVE_MOSS;
                        } else if ceil_solid && h % 100 < 4 {
                            blocks[i] = STALACTITE;
                        }
                    }
                    y += 1;
                }
            }
        }
    }

    /// Cave dressing: stalagmites on cave floors, stalactites under ceilings, glowing and
    /// ordinary mushrooms, moss tufts, gravel/dirt rubble patches and rare enclosed puddles.
    fn place_cave_decor(&self, blocks: &mut [u8], cx: i32, cz: i32, x0: i32, z0: i32, cols: &[(i32, Biome, f32); CHUNK_SIZE * CHUNK_SIZE], s: u32) {
        let _ = (cx, cz);
        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let (h, _, _) = cols[lz * CHUNK_SIZE + lx];
                let wx = x0 + lx as i32;
                let wz = z0 + lz as i32;
                let top_y = (h - 5).min(WORLD_HEIGHT as i32 - 6);
                let mut y = 5i32;
                while y <= top_y {
                    let i = chunk_idx(lx, y as usize, lz);
                    if blocks[i] != AIR {
                        y += 1;
                        continue;
                    }
                    // require a solid ceiling within 20 blocks so this really is a cave pocket
                    let mut ceil = -1;
                    let mut yy = y + 1;
                    while yy <= (y + 20).min(WORLD_HEIGHT as i32 - 1) {
                        let b = blocks[chunk_idx(lx, yy as usize, lz)];
                        if b != AIR && !is_plant(b) && !is_water(b) {
                            ceil = yy;
                            break;
                        }
                        yy += 1;
                    }
                    if ceil < 0 {
                        y += 1;
                        continue;
                    }
                    if y + 1 == ceil {
                        // hanging stalactite right under the ceiling
                        if hash3(wx, y, wz, s.wrapping_add(8100)) % 100 < 6 {
                            blocks[i] = STALACTITE;
                        }
                        y += 1;
                        continue;
                    }
                    let below = blocks[chunk_idx(lx, (y - 1) as usize, lz)];
                    let above = blocks[chunk_idx(lx, (y + 1) as usize, lz)];
                    if is_solid(below) && !is_plant(below) && above == AIR {
                        let hv = hash3(wx, y, wz, s.wrapping_add(8200));
                        let r = frand(hv);
                        if y < 48 && r < 0.014 {
                            blocks[i] = GLOW_MUSHROOM;
                        } else if r < 0.05 {
                            blocks[i] = STALAGMITE;
                        } else if r < 0.10 {
                            blocks[i] = if hv & 1 == 0 { CAVE_MUSHROOM } else { CAVE_MOSS };
                        } else if r < 0.17 && y < 42 {
                            // rubble / mossy patches on the cave floor
                            let f = chunk_idx(lx, (y - 1) as usize, lz);
                            if blocks[f] == STONE && perlin2(wx as f32 * 0.12, wz as f32 * 0.12, s.wrapping_add(8300)) > 0.02 {
                                blocks[f] = if hv & 2 == 0 { GRAVEL } else { DIRT };
                            }
                        } else if r > 0.985 && (8..=36).contains(&y) && below == STONE {
                            // rare puddle: an enclosed 1x1 dip on the cave floor
                            let mut enclosed = true;
                            for (dx, dz) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                                let nx = lx as i32 + dx;
                                let nz = lz as i32 + dz;
                                if !(0..CHUNK_SIZE as i32).contains(&nx)
                                    || !(0..CHUNK_SIZE as i32).contains(&nz)
                                    || blocks[chunk_idx(nx as usize, y as usize, nz as usize)] == AIR
                                {
                                    enclosed = false;
                                    break;
                                }
                            }
                            if enclosed {
                                blocks[i] = WATER;
                            }
                        }
                    }
                    y += 1;
                }
            }
        }
    }

    /// True if nothing solid (leaves count as cover) stands above (x, y, z) up to the sky.
    pub fn exposed_to_sky(&self, x: i32, y: i32, z: i32) -> bool {
        for yy in (y + 1).max(0)..WORLD_HEIGHT as i32 {
            let b = self.get_block(x, yy, z);
            if b != AIR && !is_water(b) && !is_plant(b) {
                return false;
            }
        }
        true
    }

    // ---------------- dungeons & abandoned mineshafts ----------------

    /// Dungeon room candidate for cell (gx, gz) of the 112-block dungeon grid: ~40% of cells,
    /// buried at least ~8 blocks under dry land. Returns the room center at floor level (y).
    pub fn dungeon_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(7000));
        if hv % 100 >= 40 {
            return None;
        }
        let wx = gx * DUNGEON_CELL + 12 + ((hv >> 8) % 88) as i32;
        let wz = gz * DUNGEON_CELL + 12 + ((hv >> 16) % 88) as i32;
        let y = 12 + ((hv >> 24) % 26) as i32;
        for &(dx, dz) in &[(0, 0), (-5, -5), (5, -5), (-5, 5), (5, 5)] {
            let col = self.column_info(wx + dx, wz + dz);
            if matches!(col.biome, Biome::Ocean | Biome::Beach) || col.height < (y + 12).max(SEA_LEVEL + 6) {
                return None;
            }
        }
        Some((wx, y, wz))
    }

    fn place_dungeons(&self, blocks: &mut [u8], cx: i32, cz: i32, x0: i32, z0: i32) {
        let gx0 = (x0 - 4).div_euclid(DUNGEON_CELL);
        let gx1 = (x0 + CHUNK_SIZE as i32 + 4).div_euclid(DUNGEON_CELL);
        let gz0 = (z0 - 4).div_euclid(DUNGEON_CELL);
        let gz1 = (z0 + CHUNK_SIZE as i32 + 4).div_euclid(DUNGEON_CELL);
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((wx, y, wz)) = self.dungeon_site(gx, gz) {
                    self.build_dungeon(blocks, cx, cz, wx, y, wz);
                }
            }
        }
    }

    /// 7x7x5 mossy-cobble room carved out of stone: 5x5x3 interior, a spawner in the middle and
    /// two chests in opposite corners.
    fn build_dungeon(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, base_y: i32, wz: i32) {
        let s = self.seed.wrapping_add(7100);
        for dz in -3..=3i32 {
            for dx in -3..=3i32 {
                let inner = dx.abs() <= 2 && dz.abs() <= 2;
                for yy in 0..=4i32 {
                    let id = if inner && (1..=3).contains(&yy) {
                        AIR
                    } else if hash3(wx + dx, base_y + yy, wz + dz, s) % 100 < 48 {
                        MOSSY_COBBLE
                    } else {
                        COBBLE
                    };
                    self.stamp(blocks, cx, cz, wx + dx, base_y + yy, wz + dz, id, true);
                }
            }
        }
        self.stamp(blocks, cx, cz, wx, base_y + 1, wz, SPAWNER, true);
        self.stamp(blocks, cx, cz, wx - 2, base_y + 1, wz - 2, CHEST, true);
        self.stamp(blocks, cx, cz, wx + 2, base_y + 1, wz + 2, CHEST, true);
    }

    /// Abandoned mineshaft hub candidate in the 64-block grid: ~30% of cells, buried at
    /// y 16..33. Returns the hub position (start of the 3x3 corridor cross).
    pub fn mineshaft_site(&self, gx: i32, gz: i32) -> Option<(i32, i32, i32)> {
        let hv = hash2(gx, gz, self.seed.wrapping_add(8000));
        if hv % 100 >= 30 {
            return None;
        }
        let wx = gx * MINESHAFT_CELL + 24 + ((hv >> 8) % 16) as i32;
        let wz = gz * MINESHAFT_CELL + 24 + ((hv >> 12) % 16) as i32;
        let y = 16 + ((hv >> 16) % 18) as i32;
        let col = self.column_info(wx + 1, wz + 1);
        if col.height < y + 6 {
            return None;
        }
        Some((wx, y, wz))
    }

    fn place_mineshafts(&self, blocks: &mut [u8], cx: i32, cz: i32, x0: i32, z0: i32) {
        let gx0 = (x0 - 34).div_euclid(MINESHAFT_CELL);
        let gx1 = (x0 + CHUNK_SIZE as i32 + 34).div_euclid(MINESHAFT_CELL);
        let gz0 = (z0 - 34).div_euclid(MINESHAFT_CELL);
        let gz1 = (z0 + CHUNK_SIZE as i32 + 34).div_euclid(MINESHAFT_CELL);
        for gz in gz0..=gz1 {
            for gx in gx0..=gx1 {
                if let Some((hx, hy, hz)) = self.mineshaft_site(gx, gz) {
                    let hv = hash2(gx, gz, self.seed.wrapping_add(8000));
                    self.build_mineshaft(blocks, cx, cz, hx, hy, hz, hv);
                }
            }
        }
    }

    /// Carve a corridor cell: only stone-family blocks become air, so water, caves and
    /// already-carved tunnels stay intact.
    fn carve_stone(&self, blocks: &mut [u8], cx: i32, cz: i32, gx: i32, gy: i32, gz: i32) {
        let lx = gx - cx * CHUNK_SIZE as i32;
        let lz = gz - cz * CHUNK_SIZE as i32;
        if !(0..CHUNK_SIZE as i32).contains(&lx) || !(0..CHUNK_SIZE as i32).contains(&lz) || gy < 1 || gy >= WORLD_HEIGHT as i32 {
            return;
        }
        let i = chunk_idx(lx as usize, gy as usize, lz as usize);
        if matches!(blocks[i], STONE | COAL_ORE | IRON_ORE | GOLD_ORE | DIAMOND_ORE | GRAVEL | DIRT) {
            blocks[i] = AIR;
        }
    }

    /// Cross-shaped mineshaft: a 3-wide, 3-high corridor along X and along Z (В±30 blocks from the
    /// hub), plank crossbeams with log posts every 7 blocks and a chest at some dead ends.
    fn build_mineshaft(&self, blocks: &mut [u8], cx: i32, cz: i32, hx: i32, hy: i32, hz: i32, hv: u32) {
        let reach = 30i32;
        // carve both corridors
        for x in (hx - reach)..=(hx + reach) {
            for z in hz..=hz + 2 {
                for y in hy..=hy + 2 {
                    self.carve_stone(blocks, cx, cz, x, y, z);
                }
            }
        }
        for z in (hz - reach)..=(hz + reach) {
            for x in hx..=hx + 2 {
                for y in hy..=hy + 2 {
                    self.carve_stone(blocks, cx, cz, x, y, z);
                }
            }
        }
        // timber supports: two log posts and a plank crossbeam every 7 blocks, skipping the hub
        let mut sx = hx - reach + 3;
        while sx <= hx + reach - 2 {
            if (sx - hx).abs() > 3 {
                for post_z in [hz, hz + 2] {
                    for y in hy..=hy + 1 {
                        self.stamp(blocks, cx, cz, sx, y, post_z, OAK_LOG, false);
                    }
                }
                for z in hz..=hz + 2 {
                    self.stamp(blocks, cx, cz, sx, hy + 2, z, OAK_PLANKS, false);
                }
            }
            sx += 7;
        }
        let mut sz = hz - reach + 3;
        while sz <= hz + reach - 2 {
            if (sz - hz).abs() > 3 {
                for post_x in [hx, hx + 2] {
                    for y in hy..=hy + 1 {
                        self.stamp(blocks, cx, cz, post_x, y, sz, OAK_LOG, false);
                    }
                }
                for x in hx..=hx + 2 {
                    self.stamp(blocks, cx, cz, x, hy + 2, sz, OAK_PLANKS, false);
                }
            }
            sz += 7;
        }
        // chests at (some) dead ends, guaranteed at least one per mineshaft
        let flags = (hv >> 24) & 15;
        let ends: [(i32, i32, u32); 4] = [
            (hx - reach, hz + 1, 1),
            (hx + reach, hz + 1, 2),
            (hx + 1, hz - reach, 4),
            (hx + 1, hz + reach, 8),
        ];
        let mut placed = 0;
        for &(ex, ez, bit) in &ends {
            if flags & bit != 0 || (placed == 0 && bit == 2) {
                if self.is_air_at(blocks, cx, cz, ex, hy - 1, ez) {
                    self.stamp(blocks, cx, cz, ex, hy - 1, ez, COBBLE, true);
                }
                self.stamp(blocks, cx, cz, ex, hy, ez, CHEST, true);
                placed += 1;
            }
        }
    }

    fn is_air_at(&self, blocks: &[u8], cx: i32, cz: i32, gx: i32, gy: i32, gz: i32) -> bool {
        let lx = gx - cx * CHUNK_SIZE as i32;
        let lz = gz - cz * CHUNK_SIZE as i32;
        if !(0..CHUNK_SIZE as i32).contains(&lx) || !(0..CHUNK_SIZE as i32).contains(&lz) || gy < 0 || gy >= WORLD_HEIGHT as i32 {
            return false;
        }
        blocks[chunk_idx(lx as usize, gy as usize, lz as usize)] == AIR
    }

    fn build_house(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32, w: i32, d: i32, door_side: u8, style: u8) {
        let (door_x, door_z) = match door_side {
            0 => (0, d / 2),
            1 => (w - 1, d / 2),
            _ => (w / 2, d - 1),
        };
        let (out_dx, out_dz) = match door_side {
            0 => (-1, 0),
            1 => (1, 0),
            _ => (0, 1),
        };
        let mut top = 0;
        for lz in 0..d {
            for lx in 0..w {
                top = top.max(self.column_info(wx + lx, wz + lz).height);
            }
        }
        // floor follows the ground just outside the door (so the sill meets the path) and never
        // sinks more than 2 blocks below the highest corner of the footprint
        let door_ground = self.column_info(wx + door_x + out_dx, wz + door_z + out_dz).height;
        let fy = door_ground.max(top - 2);
        let (upper, roof, corner, base, floor_out, floor_in) = match style {
            0 => (OAK_PLANKS, OAK_PLANKS, OAK_LOG, COBBLE, COBBLE, OAK_PLANKS),
            1 => (SANDSTONE, BRICKS, OAK_LOG, COBBLE, COBBLE, OAK_PLANKS),
            2 => (SANDSTONE, SANDSTONE, SANDSTONE, SANDSTONE, SANDSTONE, SANDSTONE),
            _ => (OAK_PLANKS, COBBLE, OAK_LOG, COBBLE, COBBLE, OAK_PLANKS),
        };
        for lz in 0..d {
            for lx in 0..w {
                let (gx, gz) = (wx + lx, wz + lz);
                let ground = self.column_info(gx, gz).height;
                for y in (ground + 1)..=fy {
                    self.stamp(blocks, cx, cz, gx, y, gz, base, true);
                }
                for y in (fy + 1)..=(fy + 9) {
                    self.stamp(blocks, cx, cz, gx, y, gz, AIR, true);
                }
                let edge = lx == 0 || lx == w - 1 || lz == 0 || lz == d - 1;
                let floor_id = if edge { floor_out } else { floor_in };
                self.stamp(blocks, cx, cz, gx, fy, gz, floor_id, true);
            }
        }
        // walls: cobble base course, planks/sandstone above, oak log corners and 1x2 glass windows
        for ly in 1..=4i32 {
            for lz in 0..d {
                for lx in 0..w {
                    let edge_x = lx == 0 || lx == w - 1;
                    let edge_z = lz == 0 || lz == d - 1;
                    if !edge_x && !edge_z {
                        continue;
                    }
                    let is_corner = edge_x && edge_z;
                    let mut id = if is_corner { corner } else if ly == 1 { base } else { upper };
                    if !is_corner && (ly == 2 || ly == 3) {
                        let window = if edge_x { lz == 1 || lz == d - 2 } else { lx == 1 || lx == w - 2 };
                        if window {
                            id = GLASS;
                        }
                    }
                    self.stamp(blocks, cx, cz, wx + lx, fy + ly, wz + lz, id, true);
                }
            }
        }
        // 1 wide, 2 high doorway and a porch column outside so the sill meets uneven ground
        for ly in 1..=2 {
            self.stamp(blocks, cx, cz, wx + door_x, fy + ly, wz + door_z, AIR, true);
        }
        let (ox, oz) = (wx + door_x + out_dx, wz + door_z + out_dz);
        let og = self.column_info(ox, oz).height;
        for y in (og + 1)..=fy {
            self.stamp(blocks, cx, cz, ox, y, oz, COBBLE, true);
        }
        for y in (fy + 1)..=(fy + 3) {
            self.stamp(blocks, cx, cz, ox, y, oz, AIR, true);
        }
        // furniture: a chest in the corner, crafting table at the back, furnace in long houses
        self.stamp(blocks, cx, cz, wx + 1, fy + 1, wz + 1, CHEST, true);
        self.stamp(blocks, cx, cz, wx + w - 2, fy + 1, wz + d - 2, CRAFTING_TABLE, true);
        if w >= 7 {
            self.stamp(blocks, cx, cz, wx + w - 2, fy + 1, wz + 1, FURNACE, true);
        }
        // stepped hipped roof with a one block overhang
        for y in (fy + 5)..=(fy + 9) {
            let inset = y - (fy + 5) - 1;
            let (x0, x1, z0, z1) = (inset, w - 1 - inset, inset, d - 1 - inset);
            if x0 > x1 || z0 > z1 {
                break;
            }
            for lz in z0..=z1 {
                for lx in x0..=x1 {
                    self.stamp(blocks, cx, cz, wx + lx, y, wz + lz, roof, true);
                }
            }
        }
    }

    /// Stepped 11x11 jungle temple: mossy stone-brick tiers, an inner treasure room open on the
    /// +Z side and two chests in opposite corners.
    fn build_jungle_temple(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32) {
        let s = self.seed.wrapping_add(9100);
        let mut y0 = SEA_LEVEL;
        for dz in -5..=5i32 {
            for dx in -5..=5i32 {
                y0 = y0.max(self.column_info(wx + dx, wz + dz).height);
            }
        }
        let brick = |dx: i32, y: i32, dz: i32| -> u8 {
            if hash3(wx + dx, y, wz + dz, s) % 100 < 38 { MOSSY_COBBLE } else { STONE_BRICKS }
        };
        // level the base: fill from the terrain up to y0 and pave the floor at y0
        for dz in -5..=5i32 {
            for dx in -5..=5i32 {
                let g = self.column_info(wx + dx, wz + dz).height;
                for y in (g + 1)..=y0 {
                    let id = if hash3(wx + dx, y, wz + dz, s.wrapping_add(1)) % 100 < 30 { MOSSY_COBBLE } else { COBBLE };
                    self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, id, true);
                }
                self.stamp(blocks, cx, cz, wx + dx, y0, wz + dz, brick(dx, y0, dz), true);
            }
        }
        // five solid tiers (half-extents 5,4,3,2,1): heights 3,2,2,2,2
        let tiers: [(i32, i32, i32); 5] = [(5, 1, 3), (4, 4, 5), (3, 6, 7), (2, 8, 9), (1, 10, 11)];
        for (half, y_from, y_to) in tiers {
            for dz in -half..=half {
                for dx in -half..=half {
                    for y in (y0 + y_from)..=(y0 + y_to) {
                        self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, brick(dx, y, dz), true);
                    }
                }
            }
        }
        // treasure room 5x5x2 inside the lowest tier (floor y0, air y0+1..=y0+2, ceiling y0+3)
        for dz in -2..=2i32 {
            for dx in -2..=2i32 {
                self.stamp(blocks, cx, cz, wx + dx, y0 + 1, wz + dz, AIR, true);
                self.stamp(blocks, cx, cz, wx + dx, y0 + 2, wz + dz, AIR, true);
            }
        }
        // entrance corridor through the +Z wall and a short stone porch outside
        for dz in 3..=5i32 {
            for y in 1..=2 {
                self.stamp(blocks, cx, cz, wx, y0 + y, wz + dz, AIR, true);
            }
        }
        for dz in 6..=7i32 {
            for dx in -1..=1i32 {
                let (gx, gz) = (wx + dx, wz + dz);
                let g = self.column_info(gx, gz).height;
                for y in (g + 1)..=y0 {
                    self.stamp(blocks, cx, cz, gx, y, gz, COBBLE, true);
                }
                for y in (y0 + 1)..=(y0 + 4) {
                    self.stamp(blocks, cx, cz, gx, y, gz, AIR, true);
                }
            }
        }
        // two chests in opposite corners of the room
        self.stamp(blocks, cx, cz, wx - 2, y0 + 1, wz - 2, CHEST, true);
        self.stamp(blocks, cx, cz, wx + 2, y0 + 1, wz + 2, CHEST, true);
    }

    /// 5x5 snow igloo with ice windows, a stepped dome roof and a small warm porch.
    fn build_igloo(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32) {
        let mut y0 = SEA_LEVEL;
        for dz in -2..=2i32 {
            for dx in -2..=2i32 {
                y0 = y0.max(self.column_info(wx + dx, wz + dz).height);
            }
        }
        for dz in -2..=2i32 {
            for dx in -2..=2i32 {
                let (gx, gz) = (wx + dx, wz + dz);
                let g = self.column_info(gx, gz).height;
                for y in (g + 1)..=y0 {
                    self.stamp(blocks, cx, cz, gx, y, gz, SNOW, true);
                }
                let edge = dx.abs() == 2 || dz.abs() == 2;
                self.stamp(blocks, cx, cz, gx, y0, gz, SNOW, true);
                for y in 1..=3 {
                    self.stamp(blocks, cx, cz, gx, y0 + y, gz, if edge { SNOW } else { AIR }, true);
                }
                self.stamp(blocks, cx, cz, gx, y0 + 4, gz, SNOW, true);
            }
        }
        // stepped dome
        for dz in -1..=1i32 {
            for dx in -1..=1i32 {
                self.stamp(blocks, cx, cz, wx + dx, y0 + 5, wz + dz, SNOW, true);
            }
        }
        self.stamp(blocks, cx, cz, wx, y0 + 6, wz, SNOW, true);
        // ice windows on three walls
        for (dx, dz) in [(2i32, 0i32), (-2, 0), (0, -2)] {
            for y in 1..=2 {
                self.stamp(blocks, cx, cz, wx + dx, y0 + y, wz + dz, ICE, true);
            }
        }
        // doorway on +Z and a porch step
        for y in 1..=2 {
            self.stamp(blocks, cx, cz, wx, y0 + y, wz + 2, AIR, true);
        }
        let (ox, oz) = (wx, wz + 3);
        let og = self.column_info(ox, oz).height;
        for y in (og + 1)..=y0 {
            self.stamp(blocks, cx, cz, ox, y, oz, SNOW, true);
        }
        for y in (y0 + 1)..=(y0 + 3) {
            self.stamp(blocks, cx, cz, ox, y, oz, AIR, true);
        }
        // furniture: chest, furnace and crafting table around the 3x3 interior
        self.stamp(blocks, cx, cz, wx - 1, y0 + 1, wz - 1, CHEST, true);
        self.stamp(blocks, cx, cz, wx + 1, y0 + 1, wz - 1, FURNACE, true);
        self.stamp(blocks, cx, cz, wx + 1, y0 + 1, wz + 1, CRAFTING_TABLE, true);
    }

    /// 7x7 fortified tower 13 blocks tall: cobble/log walls with mossy patches, glass slits, a
    /// plank spiral staircase along the inner walls, a battlemented top platform and a chest.
    fn build_outpost(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32) {
        let s = self.seed.wrapping_add(9200);
        let mut y0 = SEA_LEVEL;
        for dz in -3..=3i32 {
            for dx in -3..=3i32 {
                y0 = y0.max(self.column_info(wx + dx, wz + dz).height);
            }
        }
        let height = 13i32;
        for dz in -3..=3i32 {
            for dx in -3..=3i32 {
                let (gx, gz) = (wx + dx, wz + dz);
                let g = self.column_info(gx, gz).height;
                for y in (g + 1)..=y0 {
                    let id = if hash3(gx, y, gz, s) % 100 < 25 { MOSSY_COBBLE } else { COBBLE };
                    self.stamp(blocks, cx, cz, gx, y, gz, id, true);
                }
                self.stamp(blocks, cx, cz, gx, y0, gz, COBBLE, true);
                let edge = dx.abs() == 3 || dz.abs() == 3;
                let corner = dx.abs() == 3 && dz.abs() == 3;
                for y in 1..=height {
                    let id = if !edge {
                        AIR
                    } else if corner {
                        OAK_LOG
                    } else if y == height {
                        OAK_PLANKS
                    } else if hash3(gx, y0 + y, gz, s) % 100 < 22 {
                        MOSSY_COBBLE
                    } else {
                        COBBLE
                    };
                    self.stamp(blocks, cx, cz, gx, y0 + y, gz, id, true);
                }
            }
        }
        // top platform, log corners and alternating battlements
        for dz in -3..=3i32 {
            for dx in -3..=3i32 {
                let inner = dx.abs() <= 2 && dz.abs() <= 2;
                let id = if inner {
                    OAK_PLANKS
                } else if dx.abs() == 3 && dz.abs() == 3 {
                    OAK_LOG
                } else if hash3(wx + dx, y0 + 13, wz + dz, s) % 100 < 25 {
                    MOSSY_COBBLE
                } else {
                    COBBLE
                };
                self.stamp(blocks, cx, cz, wx + dx, y0 + 13, wz + dz, id, true);
                if !inner && (dx + dz).rem_euclid(2) == 0 {
                    let m = if (dx.abs() == 3 && dz == 0) || (dz.abs() == 3 && dx == 0) { BRICKS } else { COBBLE };
                    self.stamp(blocks, cx, cz, wx + dx, y0 + 14, wz + dz, m, true);
                }
            }
        }
        // glass slits
        for &yrel in &[5i32, 9] {
            for (dx, dz) in [(3i32, 0i32), (-3, 0), (0, 3), (0, -3)] {
                self.stamp(blocks, cx, cz, wx + dx, y0 + yrel, wz + dz, GLASS, true);
                self.stamp(blocks, cx, cz, wx + dx, y0 + yrel + 1, wz + dz, GLASS, true);
            }
        }
        // plank spiral stairs hugging the inner walls, one block up per step
        let spiral: [(i32, i32); 13] = [
            (-2, -2), (-1, -2), (0, -2), (1, -2), (2, -2), (2, -1), (2, 0), (2, 1), (2, 2), (1, 2), (0, 2), (-1, 2), (-2, 2),
        ];
        for (i, &(dx, dz)) in spiral.iter().enumerate() {
            self.stamp(blocks, cx, cz, wx + dx, y0 + 1 + i as i32, wz + dz, OAK_PLANKS, true);
        }
        // doorway on +Z and a cobble porch
        for y in 1..=2 {
            self.stamp(blocks, cx, cz, wx, y0 + y, wz + 3, AIR, true);
        }
        let (ox, oz) = (wx, wz + 4);
        let og = self.column_info(ox, oz).height;
        for y in (og + 1)..=y0 {
            self.stamp(blocks, cx, cz, ox, y, oz, COBBLE, true);
        }
        for y in (y0 + 1)..=(y0 + 3) {
            self.stamp(blocks, cx, cz, ox, y, oz, AIR, true);
        }
        // reward chest on the top platform
        self.stamp(blocks, cx, cz, wx + 2, y0 + 14, wz - 2, CHEST, true);
    }

    /// Sunken ship resting on the seabed: 9x5 oak hull with log ribs, open hold (air pocket
    /// carved out of the water), broken bow, mast with a yard and two chests inside.
    fn build_shipwreck(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, base_y: i32, wz: i32) {
        let s = self.seed.wrapping_add(9300);
        let y0 = base_y + 1;
        let half_w = |x: i32| -> i32 { if x.abs() <= 3 { 2 } else { 1 } };
        for x in -4..=4i32 {
            let w = half_w(x);
            let end = x == -4 || x == 4;
            for dz in -w..=w {
                let (gx, gz) = (wx + x, wz + dz);
                // hull bottom
                self.stamp(blocks, cx, cz, gx, y0, gz, OAK_PLANKS, true);
                for yy in 1..=2 {
                    let side_wall = dz.abs() == w;
                    let id = if (end && dz == 0) || side_wall {
                        if hash3(gx, y0 + yy, gz, s) % 100 < 30 { OAK_LOG } else { OAK_PLANKS }
                    } else {
                        AIR // hold interior displaces the sea water
                    };
                    self.stamp(blocks, cx, cz, gx, y0 + yy, gz, id, true);
                }
            }
        }
        // broken bow: open the top of the +X end, and tear a hole in the +Z side near the stern
        self.stamp(blocks, cx, cz, wx + 4, y0 + 2, wz, AIR, true);
        self.stamp(blocks, cx, cz, wx - 1, y0 + 2, wz + 2, AIR, true);
        self.stamp(blocks, cx, cz, wx - 2, y0 + 2, wz + 2, AIR, true);
        // surviving ribs on the upper edge
        for x in [-3i32, -1, 1, 3] {
            let w = half_w(x);
            self.stamp(blocks, cx, cz, wx + x, y0 + 3, wz + w, OAK_PLANKS, true);
            self.stamp(blocks, cx, cz, wx + x, y0 + 3, wz - w, OAK_PLANKS, true);
        }
        // mast with a plank yard across the open hold
        for y in 0..=6 {
            self.stamp(blocks, cx, cz, wx, y0 + y, wz, OAK_LOG, true);
        }
        for dz in -2..=2 {
            self.stamp(blocks, cx, cz, wx, y0 + 5, wz + dz, OAK_PLANKS, true);
        }
        // treasure chests fore and aft on the hold floor
        self.stamp(blocks, cx, cz, wx - 3, y0 + 1, wz, CHEST, true);
        self.stamp(blocks, cx, cz, wx + 3, y0 + 1, wz, CHEST, true);
    }

    fn build_pyramid(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32) {
        // 9x9 sandstone pyramid with a small treasure chamber
        let mut ground = 0;
        for dz in -4..=4 {
            for dx in -4..=4 {
                ground = ground.max(self.column_info(wx + dx, wz + dz).height);
            }
        }
        let y0 = ground + 1;
        // foundation to level the footprint
        for dz in -4..=4 {
            for dx in -4..=4 {
                let h = self.column_info(wx + dx, wz + dz).height;
                for y in (h + 1)..y0 {
                    self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, SANDSTONE, true);
                }
                // clear above the footprint so trees/plants don't poke through
                for y in y0..(y0 + 6) {
                    self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, AIR, true);
                }
            }
        }
        for layer in 0..5i32 {
            let half = 4 - layer;
            for dz in -half..=half {
                for dx in -half..=half {
                    let mut id = SANDSTONE;
                    if layer <= 1 && dx.abs() <= 2 && dz.abs() <= 2 { continue; } // 2-high chamber
                    if layer == 0 && dx == 0 && dz == 4 { continue; } // entrance
                    if (dx.abs() == half || dz.abs() == half) && ((dx + dz + layer) & 3) == 0 && layer > 0 {
                        id = SANDSTONE; // subtle pattern point
                    }
                    self.stamp(blocks, cx, cz, wx + dx, y0 + layer, wz + dz, id, true);
                }
            }
        }
        // chamber: floor gold, clearing part of layer 0 handled above; cover with layer 1 (already placed)
        self.stamp(blocks, cx, cz, wx, y0, wz, GOLD_BLOCK, true);
        self.stamp(blocks, cx, cz, wx, y0 + 5, wz, GOLD_BLOCK, true);
    }

    fn build_tower(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wz: i32) {
        // ruined 5x5 watchtower, 14 blocks tall, with a 7x7 platform and crenellations
        let h_all: Vec<i32> = (-2..=2)
            .flat_map(|dz| (-2..=2).map(move |dx| (dx, dz)))
            .map(|(dx, dz)| self.column_info(wx + dx, wz + dz).height)
            .collect();
        let ground = *h_all.iter().max().unwrap_or(&70);
        let y0 = ground + 1;
        let mut idx = 0;
        for dz in -2..=2 {
            for dx in -2..=2 {
                let h = h_all[idx];
                idx += 1;
                for y in (h + 1)..y0 {
                    self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, COBBLE, true);
                }
                for y in y0..(y0 + 18) {
                    self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, AIR, true);
                }
            }
        }
        // floor
        for dz in -2..=2 {
            for dx in -2..=2 {
                self.stamp(blocks, cx, cz, wx + dx, y0 - 1, wz + dz, STONE_BRICKS, true);
            }
        }
        // walls
        for ly in 0..14i32 {
            let y = y0 + ly;
            for dz in -2i32..=2 {
                for dx in -2i32..=2 {
                    let edge = dx.abs() == 2 || dz.abs() == 2;
                    if !edge {
                        continue;
                    }
                    let corner = dx.abs() == 2 && dz.abs() == 2;
                    let mut id = if corner {
                        OAK_LOG
                    } else if (ly + ((dx + dz + 8) % 2)) % 4 == 3 {
                        COBBLE
                    } else {
                        STONE_BRICKS
                    };
                    // door on the +Z side
                    if dx == 0 && dz == 2 && ly < 2 {
                        continue;
                    }
                    // windows
                    let window = (ly == 4 || ly == 9) && ((dx == 0 && dz.abs() == 2) || (dz == 0 && dx.abs() == 2));
                    if window {
                        continue;
                    }
                    // ruined gaps
                    if ly > 7 && hash3(wx + dx, ly, wz + dz, self.seed.wrapping_add(6111)) % 9 == 0 {
                        continue;
                    }
                    let _ = &mut id;
                    self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, id, true);
                }
            }
        }
        // platform + crenellations
        let py = y0 + 14;
        for dz in -3i32..=3 {
            for dx in -3i32..=3 {
                self.stamp(blocks, cx, cz, wx + dx, py, wz + dz, STONE_BRICKS, true);
            }
        }
        for dz in -3i32..=3 {
            for dx in -3i32..=3 {
                if dx.abs() == 3 || dz.abs() == 3 {
                    if (dx + dz).rem_euclid(2) == 0 || (dx.abs() == 3 && dz.abs() == 3) {
                        let top_id = if (dx.abs() == 3 && dz.abs() == 3) { COBBLE } else { STONE_BRICKS };
                        self.stamp(blocks, cx, cz, wx + dx, py + 1, wz + dz, top_id, true);
                    }
                }
            }
        }
    }

    fn stamp(&self, blocks: &mut [u8], cx: i32, cz: i32, wx: i32, wy: i32, wz: i32, id: u8, force: bool) {
        if wy < 0 || wy >= WORLD_HEIGHT as i32 {
            return;
        }
        let lx = wx - cx * CHUNK_SIZE as i32;
        let lz = wz - cz * CHUNK_SIZE as i32;
        if !(0..CHUNK_SIZE as i32).contains(&lx) || !(0..CHUNK_SIZE as i32).contains(&lz) {
            return;
        }
        let i = chunk_idx(lx as usize, wy as usize, lz as usize);
        if force || blocks[i] == AIR || is_plant(blocks[i]) {
            blocks[i] = id;
        }
    }

    #[inline]
    pub fn get_block(&self, x: i32, y: i32, z: i32) -> u8 {
        if y < 0 {
            return BEDROCK;
        }
        if y >= WORLD_HEIGHT as i32 {
            return AIR;
        }
        let cx = x >> 4;
        let cz = z >> 4;
        match self.chunks.get(&(cx, cz)) {
            Some(c) => c.blocks[chunk_idx((x & 15) as usize, y as usize, (z & 15) as usize)],
            None => AIR,
        }
    }

    /// Record a block edit coming from the network (or a remote player): always stored in the
    /// chunk edit map so future chunk generation reproduces it, and applied immediately when the
    /// target chunk is already loaded (with neighbour remesh flags).
    pub fn add_edit(&mut self, x: i32, y: i32, z: i32, id: u8) {
        if !(0..WORLD_HEIGHT as i32).contains(&y) {
            return;
        }
        let cx = x >> 4;
        let cz = z >> 4;
        let idx = chunk_idx((x & 15) as usize, y as usize, (z & 15) as usize);
        self.edits.entry((cx, cz)).or_default().insert(idx as u16, id);
        let mut changed = false;
        if let Some(ch) = self.chunks.get_mut(&(cx, cz)) {
            if ch.blocks[idx] != id {
                ch.blocks[idx] = id;
                ch.dirty = true;
                changed = true;
            }
        }
        if changed {
            for (dx, dz) in [(0, -1), (0, 1), (-1, 0), (1, 0)] {
                if let Some(n) = self.chunks.get_mut(&(cx + dx, cz + dz)) {
                    n.dirty = true;
                }
            }
            if is_redstone_component(id) {
                self.redstone_cells.insert((x, y, z));
            } else {
                self.redstone_cells.remove(&(x, y, z));
            }
        }
    }

    pub fn set_block(&mut self, x: i32, y: i32, z: i32, id: u8) -> bool {
        if y < 0 || y >= WORLD_HEIGHT as i32 {
            return false;
        }
        let cx = x >> 4;
        let cz = z >> 4;
        let lx = (x & 15) as usize;
        let lz = (z & 15) as usize;
        let idx = chunk_idx(lx, y as usize, lz);
        let Some(chunk) = self.chunks.get_mut(&(cx, cz)) else { return false };
        let old = chunk.blocks[idx];
        if old == id {
            return false;
        }
        chunk.blocks[idx] = id;
        chunk.dirty = true;
        self.edits.entry((cx, cz)).or_default().insert(idx as u16, id);
        // redstone bookkeeping: component index, lever state cleanup and dirty flag
        if is_redstone_component(id) {
            self.redstone_cells.insert((x, y, z));
        } else {
            self.redstone_cells.remove(&(x, y, z));
        }
        if old == LEVER && id != LEVER {
            self.levers_on.remove(&(x, y, z));
        }
        if (old == REPEATER_OFF || old == REPEATER_ON) && id != REPEATER_OFF && id != REPEATER_ON {
            self.repeaters.remove(&(x, y, z));
        }
        if (old == OBSERVER || old == OBSERVER_ON) && id != OBSERVER && id != OBSERVER_ON {
            self.observers.remove(&(x, y, z));
        }
        if (id == OBSERVER || id == OBSERVER_ON) && !self.observers.contains_key(&(x, y, z)) {
            self.observers.insert((x, y, z), ObserverState { dir: 0, pulse: 0.0 });
        }
        if old == TNT_ARMED && id != TNT_ARMED {
            self.tnt_fuses.remove(&(x, y, z));
        }
        // observers watching this cell pulse for 0.2 s (they face the changed cell)
        for d in DIRS6 {
            let n = (x + d.0, y + d.1, z + d.2);
            let nid = self.get_block(n.0, n.1, n.2);
            if nid == OBSERVER || nid == OBSERVER_ON {
                if let Some(st) = self.observers.get_mut(&n) {
                    let od = DIRS6[st.dir as usize % 6];
                    if (n.0 + od.0, n.1 + od.1, n.2 + od.2) == (x, y, z) {
                        st.pulse = 0.2;
                        self.redstone_dirty = true;
                    }
                }
            }
        }
        if (old == PISTON || old == STICKY_PISTON) && id != PISTON && id != STICKY_PISTON {
            self.pistons.remove(&(x, y, z));
        }
        if matches!(old, REDSTONE_NOT | REDSTONE_AND | REDSTONE_OR)
            && !matches!(id, REDSTONE_NOT | REDSTONE_AND | REDSTONE_OR)
        {
            self.gates.remove(&(x, y, z));
        }
        if matches!(old, TOGGLE_OFF | TOGGLE_ON) && !matches!(id, TOGGLE_OFF | TOGGLE_ON) {
            self.toggles.remove(&(x, y, z));
        }
        if id == FIRE {
            self.fire_cells.insert((x, y, z));
            self.fire_life.entry((x, y, z)).or_insert(4.0);
        } else {
            self.fire_cells.remove(&(x, y, z));
            self.fire_life.remove(&(x, y, z));
        }
        if is_redstone_component(old) || is_redstone_component(id) {
            self.redstone_dirty = true;
        } else {
            for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                if is_redstone_component(self.get_block(x + dx, y + dy, z + dz)) {
                    self.redstone_dirty = true;
                    break;
                }
            }
        }
        // Lighting is baked into chunk meshes and computed per 3x3 chunk window: when an edit
        // changes whether a cell blocks or emits light, every chunk in the 3x3 neighbourhood must
        // rebuild (light reaches up to 14 blocks, so it can cross one chunk border). Water levels
        // and plants-to-air edits don't affect light and keep the cheap border-only invalidation.
        let light_cell = |b: u8| def(b).opaque || matches!(b, TORCH | GLOW_MUSHROOM | REDSTONE_TORCH | REDSTONE_LAMP_ON) || is_lava(b);
        if light_cell(old) != light_cell(id) {
            for dcz in -1..=1 {
                for dcx in -1..=1 {
                    if let Some(n) = self.chunks.get_mut(&(cx + dcx, cz + dcz)) { n.dirty = true; }
                }
            }
        } else {
            if lx == 0 {
                if let Some(n) = self.chunks.get_mut(&(cx - 1, cz)) { n.dirty = true; }
            }
            if lx == 15 {
                if let Some(n) = self.chunks.get_mut(&(cx + 1, cz)) { n.dirty = true; }
            }
            if lz == 0 {
                if let Some(n) = self.chunks.get_mut(&(cx, cz - 1)) { n.dirty = true; }
            }
            if lz == 15 {
                if let Some(n) = self.chunks.get_mut(&(cx, cz + 1)) { n.dirty = true; }
            }
        }
        true
    }

    pub fn is_loaded(&self, x: i32, z: i32) -> bool {
        self.chunks.contains_key(&(x >> 4, z >> 4))
    }

    pub fn highest_solid(&self, x: i32, z: i32) -> Option<i32> {
        if !self.is_loaded(x, z) {
            return None;
        }
        for y in (0..WORLD_HEIGHT as i32).rev() {
            let id = self.get_block(x, y, z);
            if is_solid(id) {
                return Some(y);
            }
        }
        None
    }

    /// Copy of the chunk plus a 1-block border from neighbours, for background meshing.
    pub fn padded_snapshot(&self, cx: i32, cz: i32) -> Vec<u8> {
        let pad = crate::mesh::PAD;
        let mut local = vec![0u8; pad * pad * WORLD_HEIGHT];
        let x0 = cx * CHUNK_SIZE as i32 - 1;
        let z0 = cz * CHUNK_SIZE as i32 - 1;
        for y in 0..WORLD_HEIGHT as i32 {
            for pz in 0..pad as i32 {
                let wz = z0 + pz;
                for px in 0..pad as i32 {
                    let wx = x0 + px;
                    local[(y as usize * pad + pz as usize) * pad + px as usize] = self.get_block(wx, y, wz);
                }
            }
        }
        local
    }

    // ---------------- water simulation ----------------

    pub fn enqueue_water(&mut self, x: i32, y: i32, z: i32) {
        if !(0..WORLD_HEIGHT as i32).contains(&y) {
            return;
        }
        if self.water_queued.insert((x, y, z)) {
            self.water_pending.push_back((x, y, z));
        }
    }

    /// Wake up water and lava cells affected by a block change at (x, y, z).
    pub fn notify_fluid(&mut self, x: i32, y: i32, z: i32) {
        for (dx, dy, dz) in [(0, 0, 0), (1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
            let (nx, ny, nz) = (x + dx, y + dy, z + dz);
            let b = self.get_block(nx, ny, nz);
            if is_water(b) {
                self.enqueue_water(nx, ny, nz);
            }
            if is_lava(b) {
                self.enqueue_lava(nx, ny, nz);
            }
        }
    }

    pub fn enqueue_lava(&mut self, x: i32, y: i32, z: i32) {
        if !(0..WORLD_HEIGHT as i32).contains(&y) {
            return;
        }
        if self.lava_queued.insert((x, y, z)) {
            self.lava_pending.push_back((x, y, z));
        }
    }

    /// Advance the lava simulation (slower than water). Returns quenched cell positions.
    pub fn tick_lava(&mut self, dt: f32) -> Vec<(i32, i32, i32)> {
        self.lava_timer += dt;
        let mut steps = 0;
        while self.lava_timer >= LAVA_TICK && steps < 2 {
            self.lava_timer -= LAVA_TICK;
            self.lava_step();
            steps += 1;
        }
        if self.lava_timer > LAVA_TICK {
            self.lava_timer = 0.0;
        }
        std::mem::take(&mut self.lava_events)
    }

    /// Run lava ticks immediately (tests and deterministic catch-up).
    pub fn lava_ticks(&mut self, n: usize) {
        for _ in 0..n {
            self.lava_step();
        }
    }

    pub fn is_lava_pending(&self) -> bool {
        !self.lava_pending.is_empty()
    }

    fn lava_step(&mut self) {
        let mut budget = 600usize;
        while budget > 0 {
            let Some((x, y, z)) = self.lava_pending.pop_front() else { break };
            if !self.lava_queued.remove(&(x, y, z)) {
                continue;
            }
            budget -= 1;
            if !self.is_loaded(x, z) {
                continue;
            }
            self.process_lava(x, y, z);
        }
    }

    fn set_lava_fluid(&mut self, x: i32, y: i32, z: i32, id: u8) {
        if self.set_block(x, y, z, id) {
            self.enqueue_lava(x, y, z);
            for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                let (nx, ny, nz) = (x + dx, y + dy, z + dz);
                let b = self.get_block(nx, ny, nz);
                if is_lava(b) {
                    self.enqueue_lava(nx, ny, nz);
                }
                if is_water(b) {
                    self.enqueue_water(nx, ny, nz);
                }
            }
        }
    }

    fn process_lava(&mut self, x: i32, y: i32, z: i32) {
        let id = self.get_block(x, y, z);
        if !is_lava(id) {
            return;
        }
        // quench: water touching lava turns it to obsidian (source) or cobblestone (flowing)
        for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, 1, 0), (0, -1, 0)] {
            if is_water(self.get_block(x + dx, y + dy, z + dz)) {
                let new_id = if id == LAVA { OBSIDIAN } else { COBBLE };
                if self.set_block(x, y, z, new_id) {
                    self.lava_events.push((x, y, z));
                    self.notify_fluid(x, y, z);
                }
                return;
            }
        }
        // re-evaluate the level of flowing cells (sources are permanent)
        if id != LAVA {
            let above = self.get_block(x, y + 1, z);
            let new_id: u8;
            if is_lava(above) {
                new_id = LAVA_FALLING;
            } else {
                let cur: u8 = if id == LAVA_FALLING { 5 } else { lava_level(id).unwrap_or(5) };
                let mut best: u8 = cur.saturating_add(1).min(5);
                for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let nid = self.get_block(x + dx, y, z + dz);
                    if is_lava(nid) {
                        let cand = if nid == LAVA || nid == LAVA_FALLING { 1 } else { lava_level(nid).unwrap_or(LAVA_FLOW_MAX) + 1 };
                        if cand < best {
                            best = cand;
                        }
                    }
                }
                new_id = if best <= LAVA_FLOW_MAX { flow_lava(best) } else { AIR };
            }
            if new_id != id {
                self.set_lava_fluid(x, y, z, new_id);
                if new_id == AIR {
                    return;
                }
            }
        }
        let id = self.get_block(x, y, z);
        if !is_lava(id) {
            return;
        }
        let below = self.get_block(x, y - 1, z);
        let enterable = |b: u8| b == AIR || is_plant(b);
        let mut supported = true;
        if enterable(below) {
            self.set_lava_fluid(x, y - 1, z, LAVA_FALLING);
            supported = false;
        } else if is_lava(below) {
            supported = false;
        }
        let (can_side, next_level) = match id {
            LAVA => (true, 1u8),
            LAVA_FALLING => (supported, 1u8),
            _ => {
                let l = lava_level(id).unwrap_or(LAVA_FLOW_MAX);
                (l < LAVA_FLOW_MAX, l + 1)
            }
        };
        if can_side && next_level <= LAVA_FLOW_MAX {
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, nz) = (x + dx, z + dz);
                let nid = self.get_block(nx, y, nz);
                if enterable(nid) {
                    self.set_lava_fluid(nx, y, nz, flow_lava(next_level));
                } else if is_lava(nid) {
                    if nid != LAVA && nid != LAVA_FALLING {
                        let l = lava_level(nid).unwrap_or(LAVA_FLOW_MAX);
                        if l > next_level {
                            self.set_lava_fluid(nx, y, nz, flow_lava(next_level));
                        }
                    }
                } else if is_water(nid) {
                    // water next to the cell lava wants to enter: wake the lava source instead
                    self.enqueue_lava(x, y, z);
                }
            }
        }
    }

    /// Advance the fluid simulation (5 ticks per second).
    pub fn tick_water(&mut self, dt: f32) {
        self.water_timer += dt;
        let mut steps = 0;
        while self.water_timer >= WATER_TICK && steps < 3 {
            self.water_timer -= WATER_TICK;
            self.water_step();
            steps += 1;
        }
        if self.water_timer > WATER_TICK {
            self.water_timer = 0.0;
        }
    }

    /// Run water ticks immediately (used by tests and for deterministic catch-up).
    pub fn water_ticks(&mut self, n: usize) {
        for _ in 0..n {
            self.water_step();
        }
    }

    pub fn is_water_pending(&self) -> bool {
        !self.water_pending.is_empty()
    }

    fn water_step(&mut self) {
        let mut budget = 800usize;
        while budget > 0 {
            let Some((x, y, z)) = self.water_pending.pop_front() else { break };
            if !self.water_queued.remove(&(x, y, z)) {
                continue;
            }
            budget -= 1;
            if !self.is_loaded(x, z) {
                continue;
            }
            self.process_water(x, y, z);
        }
    }

    fn set_fluid(&mut self, x: i32, y: i32, z: i32, id: u8) {
        if self.set_block(x, y, z, id) {
            self.enqueue_water(x, y, z);
            for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)] {
                let (nx, ny, nz) = (x + dx, y + dy, z + dz);
                let b = self.get_block(nx, ny, nz);
                if is_water(b) {
                    self.enqueue_water(nx, ny, nz);
                }
                if is_lava(b) {
                    self.enqueue_lava(nx, ny, nz);
                }
            }
        }
    }

    fn process_water(&mut self, x: i32, y: i32, z: i32) {
        let id = self.get_block(x, y, z);
        if !is_water(id) {
            return;
        }
        // 1) re-evaluate the level of flowing cells (sources are permanent)
        if id != WATER {
            let above = self.get_block(x, y + 1, z);
            let new_id: u8;
            if is_water(above) {
                new_id = FALLING_WATER;
            } else {
                let cur: u8 = if id == FALLING_WATER { 8 } else { water_level(id).unwrap_or(8) };
                let mut best: u8 = cur.saturating_add(1).min(8);
                for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let nid = self.get_block(x + dx, y, z + dz);
                    if is_water(nid) {
                        let cand = if nid == WATER || nid == FALLING_WATER { 1 } else { water_level(nid).unwrap_or(7) + 1 };
                        if cand < best {
                            best = cand;
                        }
                    }
                }
                new_id = if best <= 7 { flow_block(best) } else { AIR };
            }
            if new_id != id {
                self.set_fluid(x, y, z, new_id);
                if new_id == AIR {
                    return;
                }
            }
        }
        let id = self.get_block(x, y, z);
        if !is_water(id) {
            return;
        }
        // 2) spread downwards first, then sideways
        let below = self.get_block(x, y - 1, z);
        let enterable = |b: u8| b == AIR || is_plant(b);
        let mut supported = true;
        if enterable(below) {
            self.set_fluid(x, y - 1, z, FALLING_WATER);
            supported = false;
        } else if is_water(below) {
            // only the bottom of a waterfall column spreads sideways
            supported = false;
        }
        let (can_side, next_level) = match id {
            WATER => (true, 1u8),
            FALLING_WATER => (supported, 1u8),
            _ => {
                let l = water_level(id).unwrap_or(7);
                (l < 7, l + 1)
            }
        };
        if can_side && next_level <= 7 {
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, nz) = (x + dx, z + dz);
                let nid = self.get_block(nx, y, nz);
                if enterable(nid) {
                    self.set_fluid(nx, y, nz, flow_block(next_level));
                } else if nid != WATER && nid != FALLING_WATER && is_water(nid) {
                    let l = water_level(nid).unwrap_or(7);
                    if l > next_level {
                        self.set_fluid(nx, y, nz, flow_block(next_level));
                    }
                }
            }
        }
    }

    /// Toggle a lever at (x, y, z); returns false if the block is not a lever.
    pub fn toggle_lever(&mut self, x: i32, y: i32, z: i32) -> bool {
        if self.get_block(x, y, z) != LEVER {
            return false;
        }
        let pos = (x, y, z);
        if !self.levers_on.remove(&pos) {
            self.levers_on.insert(pos);
        }
        self.redstone_dirty = true;
        true
    }

    pub fn dust_power_at(&self, x: i32, y: i32, z: i32) -> u8 {
        self.dust_power.get(&(x, y, z)).copied().unwrap_or(0)
    }

    /// Recompute the redstone network when something changed. Returns true if it ran.
    pub fn resolve_redstone_if_dirty(&mut self) -> bool {
        if !self.redstone_dirty {
            return false;
        }
        self.resolve_redstone();
        true
    }

    /// Rebuild the component index from saved block edits (after loading a world).
    pub fn rebuild_redstone_state(&mut self) {
        self.redstone_cells.clear();
        for (&(cx, cz), map) in &self.edits {
            for (&idx, &id) in map {
                if is_redstone_component(id) {
                    let idx = idx as usize;
                    let lx = idx % CHUNK_SIZE;
                    let lz = (idx / CHUNK_SIZE) % CHUNK_SIZE;
                    let y = idx / (CHUNK_SIZE * CHUNK_SIZE);
                    self.redstone_cells.insert((cx * 16 + lx as i32, y as i32, cz * 16 + lz as i32));
                }
            }
        }
        self.redstone_dirty = !self.redstone_cells.is_empty();
        self.fire_cells.clear();
        self.fire_life.clear();
        for (&(cx, cz), map) in &self.edits {
            for (&idx, &id) in map {
                if id == FIRE {
                    let idx = idx as usize;
                    let lx = idx % CHUNK_SIZE;
                    let lz = (idx / CHUNK_SIZE) % CHUNK_SIZE;
                    let y = idx / (CHUNK_SIZE * CHUNK_SIZE);
                    let pos = (cx * 16 + lx as i32, y as i32, cz * 16 + lz as i32);
                    self.fire_cells.insert(pos);
                    self.fire_life.insert(pos, 4.0);
                }
            }
        }
    }

    /// Whether `cell` delivers a redstone signal into the adjacent `target` cell.
    fn signal_into(&self, cell: (i32, i32, i32), target: (i32, i32, i32), excited: &HashSet<(i32, i32, i32)>) -> bool {
        if !self.is_loaded(cell.0, cell.2) {
            return false;
        }
        let id = self.get_block(cell.0, cell.1, cell.2);
        match id {
            REPEATER_ON => {
                if let Some(st) = self.repeaters.get(&cell) {
                    if st.output {
                        let d = HORIZ_FACING[st.facing as usize % 4];
                        return (cell.0 + d.0, cell.1, cell.2 + d.1) == target;
                    }
                }
                false
            }
            OBSERVER_ON => {
                if let Some(st) = self.observers.get(&cell) {
                    if st.pulse > 0.0 {
                        let d = DIRS6[st.dir as usize % 6];
                        return (cell.0 - d.0, cell.1 - d.1, cell.2 - d.2) == target;
                    }
                }
                false
            }
            _ => excited.contains(&cell),
        }
    }

    /// Switch a proximity sensor between idle and active (emits redstone power while active).
    pub fn set_sensor(&mut self, x: i32, y: i32, z: i32, on: bool) -> bool {
        let cur = self.get_block(x, y, z);
        let want = if on { PROX_SENSOR_ON } else { PROX_SENSOR };
        if (cur == PROX_SENSOR || cur == PROX_SENSOR_ON) && cur != want {
            if self.set_block(x, y, z, want) {
                self.redstone_dirty = true;
                return true;
            }
        }
        false
    }

    /// Power propagation: sources (levers on, redstone torches, ON plates) emit 15 into every
    /// neighbour; an active repeater emits 15 only into its front cell. Dust loses one level per
    /// block (6-neighbour connectivity). Lamps, doors and pistons switch when powered; repeaters
    /// schedule their output after their delay. Receiver ids are swapped to their powered variants.
    pub fn resolve_redstone(&mut self) {
        self.redstone_dirty = false;
        if self.redstone_cells.is_empty() {
            self.dust_power.clear();
            return;
        }
        let is_receiver = |id: u8| {
            matches!(
                id,
                REDSTONE_LAMP_OFF | REDSTONE_LAMP_ON | DOOR_CLOSED | DOOR_OPEN | PISTON | STICKY_PISTON | TNT
                    | SPIKE_TRAP | SPIKE_TRAP_ARMED
            )
        };
        let cells: Vec<(i32, i32, i32)> = self.redstone_cells.iter().copied().collect();
        // gates / toggles placed without explicit facing (or from older saves) default to facing 0
        for &p in &cells {
            if !self.is_loaded(p.0, p.2) {
                continue;
            }
            let id = self.get_block(p.0, p.1, p.2);
            if matches!(id, REDSTONE_NOT | REDSTONE_AND | REDSTONE_OR) && !self.gates.contains_key(&p) {
                self.gates.insert(p, 0);
            } else if matches!(id, TOGGLE_OFF | TOGGLE_ON) && !self.toggles.contains_key(&p) {
                self.toggles.insert(p, (0, id == TOGGLE_ON, false));
            }
        }
        // gate/toggle output state (gates have no persistent output id; toggles store theirs)
        let mut gate_out: HashMap<(i32, i32, i32), bool> = HashMap::new();
        for &gp in self.gates.keys() {
            if self.is_loaded(gp.0, gp.2) {
                gate_out.insert(gp, false);
            }
        }
        let mut power: HashMap<(i32, i32, i32), u8> = HashMap::new();
        let mut powered: HashSet<(i32, i32, i32)> = HashSet::new();
        let mut excited: HashSet<(i32, i32, i32)> = HashSet::new();
        let mut queue: VecDeque<((i32, i32, i32), u8)> = VecDeque::new();
        // fixed-point: seed sources + active gates/toggles, drain dust BFS, re-evaluate logic
        for _pass in 0..16 {
            power.clear();
            powered.clear();
            excited.clear();
            queue.clear();
            {
                let mut seed = |power: &mut HashMap<(i32, i32, i32), u8>, powered: &mut HashSet<(i32, i32, i32)>, excited: &mut HashSet<(i32, i32, i32)>, queue: &mut VecDeque<((i32, i32, i32), u8)>, n: (i32, i32, i32)| {
                    let nid = self.get_block(n.0, n.1, n.2);
                    if nid == REDSTONE_WIRE {
                        excited.insert(n);
                        if power.get(&n).copied().unwrap_or(0) < 15 {
                            power.insert(n, 15);
                            queue.push_back((n, 15));
                        }
                    } else if is_receiver(nid) {
                        powered.insert(n);
                    }
                };
                let mut emit_from = |p: (i32, i32, i32), target: (i32, i32, i32), power: &mut HashMap<(i32, i32, i32), u8>, powered: &mut HashSet<(i32, i32, i32)>, excited: &mut HashSet<(i32, i32, i32)>, queue: &mut VecDeque<((i32, i32, i32), u8)>| {
                    excited.insert(p);
                    seed(power, powered, excited, queue, target);
                };
                for &p in &cells {
                    if !self.is_loaded(p.0, p.2) {
                        continue;
                    }
                    let id = self.get_block(p.0, p.1, p.2);
                    if id == REDSTONE_TORCH || id == PRESSURE_PLATE_ON || id == PROX_SENSOR_ON || (id == LEVER && self.levers_on.contains(&p)) {
                        excited.insert(p);
                        for d in DIRS6 {
                            seed(&mut power, &mut powered, &mut excited, &mut queue, (p.0 + d.0, p.1 + d.1, p.2 + d.2));
                        }
                    } else if id == REPEATER_ON {
                        if let Some(st) = self.repeaters.get(&p) {
                            if st.output {
                                let d = HORIZ_FACING[st.facing as usize % 4];
                                seed(&mut power, &mut powered, &mut excited, &mut queue, (p.0 + d.0, p.1, p.2 + d.1));
                            }
                        }
                    } else if id == OBSERVER_ON {
                        if let Some(st) = self.observers.get(&p) {
                            if st.pulse > 0.0 {
                                let d = DIRS6[st.dir as usize % 6];
                                seed(&mut power, &mut powered, &mut excited, &mut queue, (p.0 - d.0, p.1 - d.1, p.2 - d.2));
                            }
                        }
                    } else if matches!(id, REDSTONE_NOT | REDSTONE_AND | REDSTONE_OR)
                        && gate_out.get(&p).copied().unwrap_or(false)
                    {
                        let facing = self.gates.get(&p).copied().unwrap_or(0);
                        let (dx, dz) = HORIZ_FACING[facing as usize % 4];
                        emit_from(p, (p.0 + dx, p.1, p.2 + dz), &mut power, &mut powered, &mut excited, &mut queue);
                    } else if id == TOGGLE_ON {
                        let facing = self.toggles.get(&p).map(|s| s.0).unwrap_or(0);
                        let (dx, dz) = HORIZ_FACING[facing as usize % 4];
                        emit_from(p, (p.0 + dx, p.1, p.2 + dz), &mut power, &mut powered, &mut excited, &mut queue);
                    }
                }
            }
            while let Some((p, lv)) = queue.pop_front() {
                for d in DIRS6 {
                    let n = (p.0 + d.0, p.1 + d.1, p.2 + d.2);
                    let nid = self.get_block(n.0, n.1, n.2);
                    if nid == REDSTONE_WIRE {
                        if lv > 1 {
                            let np = lv - 1;
                            if power.get(&n).copied().unwrap_or(0) < np {
                                power.insert(n, np);
                                excited.insert(n);
                                queue.push_back((n, np));
                            }
                        }
                    } else if is_receiver(nid) {
                        powered.insert(n);
                    }
                }
            }
            let mut changed = false;
            let gates_snapshot: Vec<((i32, i32, i32), u8)> = gate_out
                .keys()
                .filter_map(|&gp| {
                    if !self.is_loaded(gp.0, gp.2) {
                        return None;
                    }
                    let id = self.get_block(gp.0, gp.1, gp.2);
                    if matches!(id, REDSTONE_NOT | REDSTONE_AND | REDSTONE_OR) {
                        Some((gp, id))
                    } else {
                        None
                    }
                })
                .collect();
            for (gp, id) in gates_snapshot {
                let facing = self.gates.get(&gp).copied().unwrap_or(0);
                let (dx, dz) = HORIZ_FACING[facing as usize % 4];
                let back = (gp.0 - dx, gp.1, gp.2 - dz);
                let side_a = (gp.0 + dz, gp.1, gp.2 - dx);
                let side_b = (gp.0 - dz, gp.1, gp.2 + dx);
                let b = self.signal_into(back, gp, &excited);
                let s = self.signal_into(side_a, gp, &excited) || self.signal_into(side_b, gp, &excited);
                let out = match id {
                    REDSTONE_NOT => !b,
                    REDSTONE_AND => b && s,
                    _ => b || s,
                };
                if gate_out.get(&gp).copied().unwrap_or(false) != out {
                    gate_out.insert(gp, out);
                    changed = true;
                }
            }
            let toggle_keys: Vec<(i32, i32, i32)> = self.toggles.keys().copied().collect();
            for tp in toggle_keys {
                if !self.is_loaded(tp.0, tp.2) {
                    continue;
                }
                let id = self.get_block(tp.0, tp.1, tp.2);
                if !matches!(id, TOGGLE_OFF | TOGGLE_ON) {
                    continue;
                }
                let Some((facing, mut out, last)) = self.toggles.get(&tp).copied() else { continue };
                let (dx, dz) = HORIZ_FACING[facing as usize % 4];
                let back = (tp.0 - dx, tp.1, tp.2 - dz);
                let inp = self.signal_into(back, tp, &excited);
                if inp && !last {
                    out = !out;
                    changed = true;
                }
                if let Some(st) = self.toggles.get_mut(&tp) {
                    st.1 = out;
                    st.2 = inp;
                }
                let want_id = if out { TOGGLE_ON } else { TOGGLE_OFF };
                if id != want_id {
                    let _ = self.set_block(tp.0, tp.1, tp.2, want_id);
                }
            }
            if !changed {
                break;
            }
        }
        self.dust_power = power;
        // repeaters: compute whether their back cell is powered and schedule output changes
        let rep_keys: Vec<(i32, i32, i32)> = self.repeaters.keys().copied().collect();
        let mut rep_wants: Vec<((i32, i32, i32), bool)> = Vec::new();
        for p in rep_keys {
            if !self.is_loaded(p.0, p.2) {
                continue;
            }
            let id = self.get_block(p.0, p.1, p.2);
            if id != REPEATER_OFF && id != REPEATER_ON {
                continue;
            }
            let Some(st) = self.repeaters.get(&p).copied() else { continue };
            let d = HORIZ_FACING[st.facing as usize % 4];
            let back = (p.0 - d.0, p.1, p.2 - d.1);
            let mut back_powered = self.dust_power.get(&back).copied().unwrap_or(0) > 0;
            if !back_powered {
                let b = self.get_block(back.0, back.1, back.2);
                if b == REDSTONE_TORCH || b == PRESSURE_PLATE_ON || b == PROX_SENSOR_ON {
                    back_powered = true;
                } else if b == LEVER && self.levers_on.contains(&back) {
                    back_powered = true;
                } else if b == REPEATER_ON {
                    if let Some(bs) = self.repeaters.get(&back) {
                        if bs.output {
                            let bd = HORIZ_FACING[bs.facing as usize % 4];
                            if (back.0 + bd.0, back.1, back.2 + bd.1) == p {
                                back_powered = true;
                            }
                        }
                    }
                }
            }
            rep_wants.push((p, back_powered));
        }
        for (p, want) in rep_wants {
            if let Some(st) = self.repeaters.get_mut(&p) {
                if want != st.output {
                    if st.pending != Some(want) {
                        st.pending = Some(want);
                        st.timer = st.delay.clamp(1, 4) as f32 * 0.2;
                    }
                } else {
                    st.pending = None;
                    st.timer = 0.0;
                }
            }
        }
        // apply receiver states (one pass; receivers never affect dust connectivity)
        for &p in &cells {
            if !self.is_loaded(p.0, p.2) {
                continue;
            }
            let id = self.get_block(p.0, p.1, p.2);
            match id {
                REDSTONE_LAMP_OFF | REDSTONE_LAMP_ON => {
                    let want = if powered.contains(&p) { REDSTONE_LAMP_ON } else { REDSTONE_LAMP_OFF };
                    if id != want {
                        self.set_block(p.0, p.1, p.2, want);
                    }
                }
                DOOR_CLOSED | DOOR_OPEN => {
                    let want = if powered.contains(&p) { DOOR_OPEN } else { DOOR_CLOSED };
                    if id != want {
                        self.set_block(p.0, p.1, p.2, want);
                    }
                }
                PISTON | STICKY_PISTON => {
                    let want_ext = powered.contains(&p);
                    if let Some(st) = self.pistons.get(&p).copied() {
                        if want_ext && !st.extended {
                            self.extend_piston(p, st.dir);
                        } else if !want_ext && st.extended {
                            self.retract_piston(p, st.dir, id == STICKY_PISTON);
                        }
                    }
                }
                TNT => {
                    if powered.contains(&p) {
                        self.arm_tnt(p, 2.5);
                    }
                }
                SPIKE_TRAP | SPIKE_TRAP_ARMED => {
                    let want = if powered.contains(&p) { SPIKE_TRAP_ARMED } else { SPIKE_TRAP };
                    if id != want {
                        self.set_block(p.0, p.1, p.2, want);
                    }
                }
                _ => {}
            }
        }
        self.redstone_dirty = false;
    }

    /// Advance delayed repeater outputs. Returns true if any repeater switched its output.
    pub fn tick_redstone(&mut self, dt: f32) -> bool {
        let mut changed = false;
        for st in self.repeaters.values_mut() {
            if let Some(target) = st.pending {
                st.timer -= dt;
                if st.timer <= 0.0 {
                    st.output = target;
                    st.pending = None;
                    st.timer = 0.0;
                    changed = true;
                }
            } else {
                st.timer = 0.0;
            }
        }
        if changed {
            // swap receiver block ids to match the new output
            let keys: Vec<((i32, i32, i32), bool)> = self.repeaters.iter().map(|(&p, s)| (p, s.output)).collect();
            for (p, out) in keys {
                let want = if out { REPEATER_ON } else { REPEATER_OFF };
                if self.is_loaded(p.0, p.2) {
                    let id = self.get_block(p.0, p.1, p.2);
                    if (id == REPEATER_OFF || id == REPEATER_ON) && id != want {
                        self.set_block(p.0, p.1, p.2, want);
                    }
                }
            }
            self.redstone_dirty = true;
        }
        changed
    }

    /// Set piston/repeater orientation at placement time (dir is a DIRS6 index for pistons,
    /// any direction for repeaters which snap to the horizontal plane).
    pub fn set_component_facing(&mut self, x: i32, y: i32, z: i32, dir: u8) {
        let pos = (x, y, z);
        match self.get_block(x, y, z) {
            PISTON | STICKY_PISTON => {
                let d = dir % 6;
                self.pistons.insert(pos, PistonState { dir: d, extended: false });
                self.redstone_dirty = true;
            }
            OBSERVER | OBSERVER_ON => {
                self.observers.insert(pos, ObserverState { dir: dir % 6, pulse: 0.0 });
                self.redstone_dirty = true;
            }
            REPEATER_OFF | REPEATER_ON => {
                let dv = DIRS6[dir as usize % 6];
                let (dx, dz) = if dv.0 == 0 && dv.2 == 0 { (0, 1) } else { (dv.0, dv.2) };
                let facing = HORIZ_FACING
                    .iter()
                    .position(|&(hx, hz)| hx == dx.signum() && hz == dz.signum())
                    .unwrap_or(2) as u8;
                let output = self.get_block(x, y, z) == REPEATER_ON;
                self.repeaters.insert(pos, RepeaterState { facing, delay: 2, output, pending: None, timer: 0.0 });
                self.redstone_dirty = true;
            }
            CONVEYOR => {
                let dv = DIRS6[dir as usize % 6];
                let (dx, dz) = if dv.0 == 0 && dv.2 == 0 { (0, 1) } else { (dv.0, dv.2) };
                let facing = HORIZ_FACING
                    .iter()
                    .position(|&(hx, hz)| hx == dx.signum() && hz == dz.signum())
                    .unwrap_or(2) as u8;
                self.conveyors.insert(pos, facing);
            }
            REDSTONE_NOT | REDSTONE_AND | REDSTONE_OR => {
                let dv = DIRS6[dir as usize % 6];
                let (dx, dz) = if dv.0 == 0 && dv.2 == 0 { (0, 1) } else { (dv.0, dv.2) };
                let facing = HORIZ_FACING
                    .iter()
                    .position(|&(hx, hz)| hx == dx.signum() && hz == dz.signum())
                    .unwrap_or(2) as u8;
                self.gates.insert(pos, facing);
                self.redstone_dirty = true;
            }
            TOGGLE_OFF | TOGGLE_ON => {
                let dv = DIRS6[dir as usize % 6];
                let (dx, dz) = if dv.0 == 0 && dv.2 == 0 { (0, 1) } else { (dv.0, dv.2) };
                let facing = HORIZ_FACING
                    .iter()
                    .position(|&(hx, hz)| hx == dx.signum() && hz == dz.signum())
                    .unwrap_or(2) as u8;
                let out = self.get_block(x, y, z) == TOGGLE_ON;
                self.toggles.insert(pos, (facing, out, false));
                self.redstone_dirty = true;
            }
            _ => {}
        }
    }

    /// Cycle a repeater's delay through 1..4 redstone ticks (RMB). Returns false if not a repeater.
    pub fn cycle_repeater(&mut self, x: i32, y: i32, z: i32) -> bool {
        let Some(st) = self.repeaters.get_mut(&(x, y, z)) else { return false };
        st.delay = if st.delay >= 4 { 1 } else { st.delay + 1 };
        true
    }

    /// Pressure plates: ON while any entity's feet cell is on the plate position.
    pub fn update_pressure_plates(&mut self, occupied: &[(i32, i32, i32)]) {
        if self.redstone_cells.is_empty() {
            return;
        }
        let cells: Vec<(i32, i32, i32)> = self.redstone_cells.iter().copied().collect();
        for p in cells {
            if !self.is_loaded(p.0, p.2) {
                continue;
            }
            let id = self.get_block(p.0, p.1, p.2);
            if id == PRESSURE_PLATE_OFF || id == PRESSURE_PLATE_ON {
                let want = if occupied.contains(&p) { PRESSURE_PLATE_ON } else { PRESSURE_PLATE_OFF };
                if id != want {
                    self.set_block(p.0, p.1, p.2, want);
                }
            }
        }
    }

    /// True if a piston may move/destroy this block. Air, liquids and plants are passable; storage,
    /// bedrock, obsidian, spawner, portals, other pistons and redstone components are immune.
    fn piston_pushable(id: u8) -> bool {
        if id == AIR || is_liquid(id) {
            return true;
        }
        if is_redstone_component(id)
            || matches!(
                id,
                BEDROCK | OBSIDIAN | SPAWNER | CHEST | FURNACE | CRAFTING_TABLE | PISTON | STICKY_PISTON | PISTON_HEAD | NETHER_PORTAL
            )
        {
            return false;
        }
        // ordinary plants are crushed by the piston
        is_plant(id) || def(id).hardness >= 0.0
    }

    fn extend_piston(&mut self, base: (i32, i32, i32), dir_idx: u8) {
        let d = DIRS6[dir_idx as usize % 6];
        let is_free = |id: u8| id == AIR || is_liquid(id) || (is_plant(id) && !is_redstone_component(id) && id != NETHER_PORTAL);
        let mut chain: Vec<(i32, i32, i32, u8)> = Vec::new();
        let mut cur = (base.0 + d.0, base.1 + d.1, base.2 + d.2);
        let mut free_at: Option<(i32, i32, i32)> = None;
        for _ in 0..12 {
            let id = self.get_block(cur.0, cur.1, cur.2);
            if is_free(id) {
                free_at = Some(cur);
                break;
            }
            if !Self::piston_pushable(id) {
                return;
            }
            chain.push((cur.0, cur.1, cur.2, id));
            cur = (cur.0 + d.0, cur.1 + d.1, cur.2 + d.2);
        }
        if free_at.is_none() {
            // the cell right after the 12th pushed block must be free as well
            let id = self.get_block(cur.0, cur.1, cur.2);
            if is_free(id) {
                free_at = Some(cur);
            } else {
                return;
            }
        }
        for &(px, py, pz, _id) in chain.iter().rev() {
            let id = self.get_block(px, py, pz);
            self.set_block(px, py, pz, AIR);
            self.set_block(px + d.0, py + d.1, pz + d.2, id);
        }
        let head = (base.0 + d.0, base.1 + d.1, base.2 + d.2);
        self.set_block(head.0, head.1, head.2, PISTON_HEAD);
        if let Some(st) = self.pistons.get_mut(&base) {
            st.extended = true;
        }
    }

    fn retract_piston(&mut self, base: (i32, i32, i32), dir_idx: u8, sticky: bool) {
        let d = DIRS6[dir_idx as usize % 6];
        let head = (base.0 + d.0, base.1 + d.1, base.2 + d.2);
        if self.get_block(head.0, head.1, head.2) == PISTON_HEAD {
            self.set_block(head.0, head.1, head.2, AIR);
        }
        if sticky {
            let src = (head.0 + d.0, head.1 + d.1, head.2 + d.2);
            let id = self.get_block(src.0, src.1, src.2);
            if id != AIR && !is_liquid(id) && !is_plant(id) && Self::piston_pushable(id) {
                self.set_block(src.0, src.1, src.2, AIR);
                self.set_block(head.0, head.1, head.2, id);
            }
        }
        if let Some(st) = self.pistons.get_mut(&base) {
            st.extended = false;
        }
    }

    /// Clean up piston state around a broken piston or head (call before removing the block).
    pub fn detach_piston_at(&mut self, x: i32, y: i32, z: i32) {
        let pos = (x, y, z);
        if let Some(st) = self.pistons.remove(&pos) {
            if st.extended {
                let d = DIRS6[st.dir as usize % 6];
                let head = (x + d.0, y + d.1, z + d.2);
                if self.get_block(head.0, head.1, head.2) == PISTON_HEAD {
                    self.set_block(head.0, head.1, head.2, AIR);
                }
            }
        }
        if self.get_block(x, y, z) == PISTON_HEAD {
            for dir_idx in 0..6u8 {
                let d = DIRS6[dir_idx as usize];
                let base = (x - d.0, y - d.1, z - d.2);
                if let Some(st) = self.pistons.get_mut(&base) {
                    if st.extended && st.dir == dir_idx {
                        st.extended = false;
                        break;
                    }
                }
            }
        }
    }

    /// Place a fire block in an air/replaceable plant cell that has solid support (below or the
    /// clicked neighbour). Returns true if fire was placed.
    pub fn ignite_at(&mut self, x: i32, y: i32, z: i32, support: (i32, i32, i32)) -> bool {
        let cur = self.get_block(x, y, z);
        if !(cur == AIR || (is_plant(cur) && cur != FIRE && cur != NETHER_PORTAL)) {
            return false;
        }
        let below_solid = is_solid(self.get_block(x, y - 1, z));
        let side_solid = is_solid(self.get_block(support.0, support.1, support.2));
        if !below_solid && !side_solid {
            return false;
        }
        self.set_block(x, y, z, FIRE)
    }

    /// Advance the fire simulation (one step every 0.8 s). Returns newly ignited positions.
    pub fn tick_fire(&mut self, dt: f32) -> Vec<(i32, i32, i32)> {
        const FIRE_TICK: f32 = 0.8;
        const MAX_FIRE: usize = 256;
        let mut ignited: Vec<(i32, i32, i32)> = Vec::new();
        self.fire_timer += dt;
        let mut steps = 0;
        while self.fire_timer >= FIRE_TICK && steps < 2 {
            self.fire_timer -= FIRE_TICK;
            steps += 1;
            self.fire_tick_count = self.fire_tick_count.wrapping_add(1);
            let cells: Vec<(i32, i32, i32)> = self.fire_cells.iter().copied().collect();
            for p in cells {
                if !self.is_loaded(p.0, p.2) {
                    continue;
                }
                if self.get_block(p.0, p.1, p.2) != FIRE {
                    self.fire_cells.remove(&p);
                    self.fire_life.remove(&p);
                    continue;
                }
                let life = self.fire_life.get(&p).copied().unwrap_or(4.0) - FIRE_TICK;
                let mut wet = false;
                for d in DIRS6 {
                    if is_liquid(self.get_block(p.0 + d.0, p.1 + d.1, p.2 + d.2)) {
                        wet = true;
                        break;
                    }
                }
                let below = self.get_block(p.0, p.1 - 1, p.2);
                let side = DIRS6.iter().any(|d| is_solid(self.get_block(p.0 + d.0, p.1 + d.1, p.2 + d.2)));
                // rain/snow puts out fire that is open to the sky
                let raining = self.precipitation_intensity() > 0.25
                    && self.precip_at(p.0, p.2) != Precip::None
                    && self.exposed_to_sky(p.0, p.1, p.2);
                if wet || raining || life <= 0.0 || (!is_solid(below) && !side) {
                    self.set_block(p.0, p.1, p.2, AIR);
                    continue;
                }
                self.fire_life.insert(p, life);
                if self.fire_cells.len() < MAX_FIRE {
                    let h = hash3(p.0, p.1, p.2, self.seed.wrapping_add((self.fire_tick_count as u32).wrapping_mul(7919)));
                    let roll = h % 100;
                    if roll < 35 {
                        let d = DIRS6[((h >> 8) % 6) as usize];
                        let n = (p.0 + d.0, p.1 + d.1, p.2 + d.2);
                        let nid = self.get_block(n.0, n.1, n.2);
                        if is_flammable(nid) && nid != FIRE {
                            if self.set_block(n.0, n.1, n.2, FIRE) {
                                ignited.push(n);
                            }
                        } else if roll < 12
                            && (nid == AIR || (is_plant(nid) && nid != FIRE && nid != NETHER_PORTAL))
                            && is_solid(self.get_block(n.0, n.1 - 1, n.2))
                        {
                            if self.set_block(n.0, n.1, n.2, FIRE) {
                                ignited.push(n);
                            }
                        }
                    }
                }
            }
        }
        if self.fire_timer > FIRE_TICK {
            self.fire_timer = 0.0;
        }
        ignited
    }

    /// Arm a TNT block: swap to TNT_ARMED and start (or shorten) its fuse.
    pub fn arm_tnt(&mut self, pos: (i32, i32, i32), fuse: f32) -> bool {
        if self.get_block(pos.0, pos.1, pos.2) != TNT {
            return false;
        }
        let f = fuse.max(0.05);
        self.tnt_fuses.insert(pos, f);
        self.set_block(pos.0, pos.1, pos.2, TNT_ARMED);
        true
    }

    /// Advance observers: pulses count down and swap OBSERVER_ON/OBSERVER block ids.
    pub fn tick_observers(&mut self, dt: f32) {
        if self.observers.is_empty() {
            return;
        }
        let keys: Vec<(i32, i32, i32)> = self.observers.keys().copied().collect();
        for p in keys {
            if !self.is_loaded(p.0, p.2) {
                continue;
            }
            let id = self.get_block(p.0, p.1, p.2);
            if id != OBSERVER && id != OBSERVER_ON {
                self.observers.remove(&p);
                continue;
            }
            let Some(mut st) = self.observers.get(&p).copied() else { continue };
            if st.pulse > 0.0 {
                st.pulse = (st.pulse - dt).max(0.0);
            }
            let want = if st.pulse > 0.0 { OBSERVER_ON } else { OBSERVER };
            self.observers.insert(p, st);
            if id != want {
                self.set_block(p.0, p.1, p.2, want);
            }
        }
    }

    /// Advance TNT fuses; exploding TNT removes blocks in a radius-4 blast, spares storage /
    /// bedrock / obsidian / spawner / portals and chain-arms nearby TNT. Returns blast positions.
    pub fn tick_tnt(&mut self, dt: f32) -> Vec<(i32, i32, i32)> {
        let mut blasts: Vec<(i32, i32, i32)> = Vec::new();
        if self.tnt_fuses.is_empty() {
            return blasts;
        }
        let keys: Vec<(i32, i32, i32)> = self.tnt_fuses.keys().copied().collect();
        let mut to_blow: Vec<(i32, i32, i32)> = Vec::new();
        for p in keys {
            if !self.is_loaded(p.0, p.2) {
                continue;
            }
            if self.get_block(p.0, p.1, p.2) != TNT_ARMED {
                self.tnt_fuses.remove(&p);
                continue;
            }
            if let Some(f) = self.tnt_fuses.get_mut(&p) {
                *f -= dt;
                if *f <= 0.0 {
                    to_blow.push(p);
                }
            }
        }
        for p in to_blow {
            self.tnt_fuses.remove(&p);
            self.explode_tnt(p, &mut blasts);
        }
        blasts
    }

    fn explode_tnt(&mut self, pos: (i32, i32, i32), blasts: &mut Vec<(i32, i32, i32)>) {
        const R: f32 = 4.0;
        let center = (pos.0 as f32 + 0.5, pos.1 as f32 + 0.5, pos.2 as f32 + 0.5);
        let mut chain: Vec<((i32, i32, i32), f32)> = Vec::new();
        for dy in -4..=4i32 {
            for dz in -4..=4i32 {
                for dx in -4..=4i32 {
                    let p = (pos.0 + dx, pos.1 + dy, pos.2 + dz);
                    if p == pos {
                        continue;
                    }
                    let c = (p.0 as f32 + 0.5, p.1 as f32 + 0.5, p.2 as f32 + 0.5);
                    let dist = ((c.0 - center.0).powi(2) + (c.1 - center.1).powi(2) + (c.2 - center.2).powi(2)).sqrt();
                    if dist > R {
                        continue;
                    }
                    let id = self.get_block(p.0, p.1, p.2);
                    if id == AIR || is_liquid(id) {
                        continue;
                    }
                    if matches!(id, BEDROCK | OBSIDIAN | CHEST | FURNACE | CRAFTING_TABLE | SPAWNER | NETHER_PORTAL) {
                        continue;
                    }
                    if id == TNT || id == TNT_ARMED {
                        chain.push((p, 0.45 + dist * 0.08));
                        continue;
                    }
                    self.set_block(p.0, p.1, p.2, AIR);
                }
            }
        }
        self.tnt_fuses.remove(&pos);
        self.set_block(pos.0, pos.1, pos.2, AIR);
        for (p, f) in chain {
            match self.get_block(p.0, p.1, p.2) {
                TNT => {
                    self.arm_tnt(p, f);
                }
                TNT_ARMED => {
                    if let Some(old) = self.tnt_fuses.get_mut(&p) {
                        if *old > f {
                            *old = f;
                        }
                    }
                }
                _ => {}
            }
        }
        blasts.push(pos);
    }

    /// Check whether an obsidian frame (outer 4 x 5, interior 2 x 3 air) sits at (x0, y0, z0).
    /// `axis_x` true: the frame plane spans X (constant z); false: spans Z (constant x).
    fn portal_frame_ok(&self, x0: i32, y0: i32, z0: i32, axis_x: bool) -> bool {
        let at = |w: i32, h: i32| -> (i32, i32, i32) {
            if axis_x {
                (x0 + w, y0 + h, z0)
            } else {
                (x0, y0 + h, z0 + w)
            }
        };
        for w in 0..4 {
            let (a, b) = (at(w, 0), at(w, 4));
            if self.get_block(a.0, a.1, a.2) != OBSIDIAN || self.get_block(b.0, b.1, b.2) != OBSIDIAN {
                return false;
            }
        }
        for h in 1..=3 {
            let (a, b) = (at(0, h), at(3, h));
            if self.get_block(a.0, a.1, a.2) != OBSIDIAN || self.get_block(b.0, b.1, b.2) != OBSIDIAN {
                return false;
            }
        }
        for h in 1..=3 {
            for w in 1..=2 {
                let c = at(w, h);
                if self.get_block(c.0, c.1, c.2) != AIR {
                    return false;
                }
            }
        }
        true
    }

    /// Try to ignite a portal from an obsidian frame cell (called when using the igniter on it).
    pub fn try_ignite_portal(&mut self, bx: i32, by: i32, bz: i32) -> bool {
        for axis_x in [true, false] {
            for dy0 in 0..5 {
                for dx0 in 0..4 {
                    let (x0, y0, z0) = if axis_x {
                        (bx - dx0, by - dy0, bz)
                    } else {
                        (bx, by - dy0, bz - dx0)
                    };
                    if self.portal_frame_ok(x0, y0, z0, axis_x) {
                        for h in 1..=3 {
                            for w in 1..=2 {
                                let (px, pz) = if axis_x { (x0 + w, z0) } else { (x0, z0 + w) };
                                self.set_block(px, y0 + h, pz, NETHER_PORTAL);
                            }
                        }
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Remove the portal field connected to (x, y, z) when part of its obsidian frame breaks.
    pub fn clear_portal_near(&mut self, x: i32, y: i32, z: i32) {
        const DIRS: [(i32, i32, i32); 6] = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];
        let mut stack: Vec<(i32, i32, i32)> = Vec::new();
        for (dx, dy, dz) in DIRS {
            let n = (x + dx, y + dy, z + dz);
            if self.get_block(n.0, n.1, n.2) == NETHER_PORTAL {
                stack.push(n);
            }
        }
        let mut cleared = 0;
        while let Some(p) = stack.pop() {
            if cleared > 64 || self.get_block(p.0, p.1, p.2) != NETHER_PORTAL {
                continue;
            }
            self.set_block(p.0, p.1, p.2, AIR);
            cleared += 1;
            for (dx, dy, dz) in DIRS {
                let n = (p.0 + dx, p.1 + dy, p.2 + dz);
                if self.get_block(n.0, n.1, n.2) == NETHER_PORTAL {
                    stack.push(n);
                }
            }
        }
    }

    /// Find an existing nether portal near (tx, tz) in this world, or build a fresh obsidian
    /// frame (with a small cleared pocket) and return the arrival spot inside its portal field.
    /// Try to open an End portal: a 3x3 ring of End Portal Frame around an air centre at the
    /// same Y level. Returns true when the centre was turned into an End Portal block.
    pub fn try_ignite_end_portal(&mut self, fx: i32, fy: i32, fz: i32) -> bool {
        for dz in -2..=2i32 {
            for dx in -2..=2i32 {
                let (cx, cz) = (fx + dx, fz + dz);
                if self.get_block(cx, fy, cz) != AIR {
                    continue;
                }
                let mut ring_ok = true;
                for rz in -1..=1i32 {
                    for rx in -1..=1i32 {
                        if rx == 0 && rz == 0 {
                            continue;
                        }
                        if self.get_block(cx + rx, fy, cz + rz) != END_PORTAL_FRAME {
                            ring_ok = false;
                            break;
                        }
                    }
                    if !ring_ok { break; }
                }
                if ring_ok {
                    self.set_block(cx, fy, cz, END_PORTAL);
                    return true;
                }
            }
        }
        false
    }

    /// Ignite an Aether portal using the same 3x3 End Portal Frame ring as the End portal,
    /// but with Aether Crystals: turns the air centre into an Aether Portal block.
    pub fn try_ignite_aether_portal(&mut self, fx: i32, fy: i32, fz: i32) -> bool {
        for dz in -2..=2i32 {
            for dx in -2..=2i32 {
                let (cx, cz) = (fx + dx, fz + dz);
                if self.get_block(cx, fy, cz) != AIR {
                    continue;
                }
                let mut ring_ok = true;
                for rz in -1..=1i32 {
                    for rx in -1..=1i32 {
                        if rx == 0 && rz == 0 {
                            continue;
                        }
                        if self.get_block(cx + rx, fy, cz + rz) != END_PORTAL_FRAME {
                            ring_ok = false;
                            break;
                        }
                    }
                    if !ring_ok {
                        break;
                    }
                }
                if ring_ok {
                    self.set_block(cx, fy, cz, AETHER_PORTAL);
                    return true;
                }
            }
        }
        false
    }

    /// Arrival point on the Aether central island, beside the return portal.
    pub fn aether_arrival(&mut self) -> Vec3 {
        for dz in -1..=1 {
            for dx in -1..=1 {
                self.ensure_chunk(dx, dz);
            }
        }
        let top = self.aether_height(3, 1).unwrap_or(80);
        Vec3::new(3.5, top as f32 + 1.02, 1.5)
    }

    /// Arrival point in the End near the central exit portal (assumes End chunks are loaded).
    pub fn end_arrival(&mut self) -> Vec3 {
        for dz in -1..=1 {
            for dx in -1..=1 {
                self.ensure_chunk(dx, dz);
            }
        }
        let y = self.highest_solid(4, 0).unwrap_or(82) as f32 + 1.02;
        Vec3::new(4.5, y, 0.5)
    }

    pub fn find_or_create_portal(&mut self, tx: i32, tz: i32) -> Vec3 {
        for dz in -1..=1 {
            for dx in -1..=1 {
                self.ensure_chunk((tx >> 4) + dx, (tz >> 4) + dz);
            }
        }
        let mut found: Option<(i32, i32, i32)> = None;
        'search: for dz in -16..=16i32 {
            for dx in -16..=16i32 {
                let x = tx + dx;
                let z = tz + dz;
                if !self.is_loaded(x, z) {
                    continue;
                }
                for y in 4..124 {
                    if self.get_block(x, y, z) == NETHER_PORTAL {
                        found = Some((x, y, z));
                        break 'search;
                    }
                }
            }
        }
        if let Some((x, y, z)) = found {
            return Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5);
        }
        let x0 = tx - 2;
        let z0 = tz;
        let y0 = if self.dimension == Dimension::Overworld {
            (self.column_info(tx, tz).height + 1).clamp(3, 118)
        } else {
            let mut best: Option<i32> = None;
            'scan: for y in 34..86 {
                let below = self.get_block(tx, y - 1, tz);
                if is_solid(below) && below != BEDROCK {
                    let mut clear = true;
                    for h in 0..4 {
                        if self.get_block(tx, y + h, tz) != AIR {
                            clear = false;
                            break;
                        }
                    }
                    if clear {
                        best = Some(y);
                        break 'scan;
                    }
                }
            }
            match best {
                Some(y) => y,
                None => {
                    let y = 48;
                    for dy in -1..=6 {
                        for dz in -2..=2 {
                            for dx in -3..=3 {
                                let b = if dy == -1 { NETHERRACK } else { AIR };
                                self.set_block(tx + dx, y + dy, tz + dz, b);
                            }
                        }
                    }
                    y
                }
            }
        };
        for w in 1..=2 {
            for h in 1..=3 {
                for dz in [-1i32, 1] {
                    self.set_block(x0 + w, y0 + h, z0 + dz, AIR);
                }
                self.set_block(x0 + w, y0 + h + 4, z0, AIR);
            }
        }
        for w in 0..4 {
            self.set_block(x0 + w, y0, z0, OBSIDIAN);
            self.set_block(x0 + w, y0 + 4, z0, OBSIDIAN);
        }
        for h in 1..=3 {
            self.set_block(x0, y0 + h, z0, OBSIDIAN);
            self.set_block(x0 + 3, y0 + h, z0, OBSIDIAN);
        }
        for w in 1..=2 {
            for h in 1..=3 {
                self.set_block(x0 + w, y0 + h, z0, NETHER_PORTAL);
            }
        }
        Vec3::new(x0 as f32 + 2.0, y0 as f32 + 1.0, z0 as f32 + 0.5)
    }

    pub fn raycast(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<RayHit> {
        self.raycast_impl(origin, dir, max_dist, false)
    }

    /// Raycast that stops at liquid blocks instead of passing through them (bucket scooping).
    pub fn raycast_liquid(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<RayHit> {
        self.raycast_impl(origin, dir, max_dist, true)
    }

    fn raycast_impl(&self, origin: Vec3, dir: Vec3, max_dist: f32, liquids: bool) -> Option<RayHit> {
        let dir = dir.normalize_or_zero();
        if dir == Vec3::ZERO {
            return None;
        }
        let mut voxel = IVec3::new(origin.x.floor() as i32, origin.y.floor() as i32, origin.z.floor() as i32);
        let step = IVec3::new(
            if dir.x > 0.0 { 1 } else if dir.x < 0.0 { -1 } else { 0 },
            if dir.y > 0.0 { 1 } else if dir.y < 0.0 { -1 } else { 0 },
            if dir.z > 0.0 { 1 } else if dir.z < 0.0 { -1 } else { 0 },
        );
        let t_delta = Vec3::new(
            if step.x != 0 { (1.0 / dir.x).abs() } else { f32::INFINITY },
            if step.y != 0 { (1.0 / dir.y).abs() } else { f32::INFINITY },
            if step.z != 0 { (1.0 / dir.z).abs() } else { f32::INFINITY },
        );
        let mut t_max = Vec3::new(
            if step.x > 0 { (voxel.x as f32 + 1.0 - origin.x) * t_delta.x } else if step.x < 0 { (origin.x - voxel.x as f32) * t_delta.x } else { f32::INFINITY },
            if step.y > 0 { (voxel.y as f32 + 1.0 - origin.y) * t_delta.y } else if step.y < 0 { (origin.y - voxel.y as f32) * t_delta.y } else { f32::INFINITY },
            if step.z > 0 { (voxel.z as f32 + 1.0 - origin.z) * t_delta.z } else if step.z < 0 { (origin.z - voxel.z as f32) * t_delta.z } else { f32::INFINITY },
        );
        let mut normal = IVec3::ZERO;
        let mut t = 0.0f32;
        for _ in 0..256 {
            let id = self.get_block(voxel.x, voxel.y, voxel.z);
            if id != AIR {
                if liquids {
                    if is_liquid(id) {
                        return Some(RayHit { block: voxel, normal, id, dist: t });
                    }
                    return None; // any solid blocks the view of the liquid
                } else if !is_liquid(id) {
                    return Some(RayHit { block: voxel, normal, id, dist: t });
                }
            }
            if t_max.x < t_max.y && t_max.x < t_max.z {
                t = t_max.x;
                if t > max_dist { return None; }
                voxel.x += step.x;
                t_max.x += t_delta.x;
                normal = IVec3::new(-step.x, 0, 0);
            } else if t_max.y < t_max.z {
                t = t_max.y;
                if t > max_dist { return None; }
                voxel.y += step.y;
                t_max.y += t_delta.y;
                normal = IVec3::new(0, -step.y, 0);
            } else {
                t = t_max.z;
                if t > max_dist { return None; }
                voxel.z += step.z;
                t_max.z += t_delta.z;
                normal = IVec3::new(0, 0, -step.z);
            }
        }
        None
    }

    pub fn save(&self, path: &str, player: &crate::player::PlayerSave, mobs: &[crate::mobs::MobSave]) -> std::io::Result<()> {
        let out = self.encode_save(player, mobs);
        fs::write(path, out)
    }

    /// Serialize the whole save file (MCR6) including the other dimension when present.
    pub fn reputation_of(&self, village: (i32, i32)) -> i32 {
        self.reputation.get(&village).copied().unwrap_or(0)
    }

    pub fn add_reputation(&mut self, village: (i32, i32), delta: i32) {
        let e = self.reputation.entry(village).or_insert(0);
        *e = (*e + delta).clamp(-crate::villagers::REP_CAP, crate::villagers::REP_CAP);
    }

    pub fn trade_state(&self, village: (i32, i32), villager: u8, offer: u8) -> (u8, u8) {
        self.trade_states.get(&(village.0, village.1, villager, offer)).copied().unwrap_or((0, 0))
    }

    pub fn set_trade_state(&mut self, village: (i32, i32), villager: u8, offer: u8, uses: u8, demand: u8) {
        let key = (village.0, village.1, villager, offer);
        if uses == 0 && demand == 0 {
            self.trade_states.remove(&key);
        } else {
            self.trade_states.insert(key, (uses, demand));
        }
    }

    pub fn clear_trade_state_for(&mut self, village: (i32, i32), villager: u8) {
        self.trade_states
            .retain(|&(rx, rz, vi, _), _| !(rx == village.0 && rz == village.1 && vi == villager));
    }

    /// Write village reputation + villager trade states for one world (MCR8 section).
    fn encode_trading(w: &World, out: &mut Vec<u8>) {
        let mut reps: Vec<(&(i32, i32), &i32)> = w.reputation.iter().collect();
        reps.sort_by_key(|(k, _)| **k);
        out.extend_from_slice(&(reps.len() as u32).to_le_bytes());
        for (&(rx, rz), &val) in reps {
            out.extend_from_slice(&rx.to_le_bytes());
            out.extend_from_slice(&rz.to_le_bytes());
            out.extend_from_slice(&val.to_le_bytes());
        }
        let mut trades: Vec<(&(i32, i32, u8, u8), &(u8, u8))> = w.trade_states.iter().collect();
        trades.sort_by_key(|(k, _)| **k);
        out.extend_from_slice(&(trades.len() as u32).to_le_bytes());
        for (&(rx, rz, vi, oi), &(uses, demand)) in trades {
            out.extend_from_slice(&rx.to_le_bytes());
            out.extend_from_slice(&rz.to_le_bytes());
            out.push(vi);
            out.push(oi);
            out.push(uses);
            out.push(demand);
        }
    }

    /// Write observer facing + armed TNT fuses for one world (MCR9 section).
    fn encode_tnt_observer(w: &World, out: &mut Vec<u8>) {
        let mut obs: Vec<(&(i32, i32, i32), &ObserverState)> = w.observers.iter().collect();
        obs.sort_by_key(|(p, _)| **p);
        out.extend_from_slice(&(obs.len() as u32).to_le_bytes());
        for (&(x, y, z), st) in obs {
            out.extend_from_slice(&x.to_le_bytes());
            out.extend_from_slice(&y.to_le_bytes());
            out.extend_from_slice(&z.to_le_bytes());
            out.push(st.dir % 6);
        }
        let mut fuses: Vec<(&(i32, i32, i32), &f32)> = w.tnt_fuses.iter().collect();
        fuses.sort_by_key(|(p, _)| **p);
        out.extend_from_slice(&(fuses.len() as u32).to_le_bytes());
        for (&(x, y, z), &f) in fuses {
            out.extend_from_slice(&x.to_le_bytes());
            out.extend_from_slice(&y.to_le_bytes());
            out.extend_from_slice(&z.to_le_bytes());
            out.extend_from_slice(&f.to_le_bytes());
        }
    }

    /// Write piston/repeater state for one world into the save stream.
    fn encode_mechanics(w: &World, out: &mut Vec<u8>) {
        let mut pistons: Vec<(&(i32, i32, i32), &PistonState)> = w.pistons.iter().collect();
        pistons.sort_by_key(|(p, _)| **p);
        out.extend_from_slice(&(pistons.len() as u32).to_le_bytes());
        for (&(x, y, z), st) in pistons {
            out.extend_from_slice(&x.to_le_bytes());
            out.extend_from_slice(&y.to_le_bytes());
            out.extend_from_slice(&z.to_le_bytes());
            out.push(st.dir);
            out.push(if st.extended { 1 } else { 0 });
        }
        let mut reps: Vec<(&(i32, i32, i32), &RepeaterState)> = w.repeaters.iter().collect();
        reps.sort_by_key(|(p, _)| **p);
        out.extend_from_slice(&(reps.len() as u32).to_le_bytes());
        for (&(x, y, z), st) in reps {
            out.extend_from_slice(&x.to_le_bytes());
            out.extend_from_slice(&y.to_le_bytes());
            out.extend_from_slice(&z.to_le_bytes());
            out.push(st.facing);
            out.push(st.delay);
            out.push(if st.output { 1 } else { 0 });
        }
    }

    pub fn encode_save6(&self, player: &crate::player::PlayerSave, mobs: &[crate::mobs::MobSave], other: Option<&World>) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(b"MCRB");
        out.push(self.dimension.index());
        out.extend_from_slice(&self.seed.to_le_bytes());
        out.extend_from_slice(&self.time.to_le_bytes());
        for v in [self.spawn.x, self.spawn.y, self.spawn.z] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        let mut edit_count: u32 = 0;
        for map in self.edits.values() {
            edit_count += map.len() as u32;
        }
        out.extend_from_slice(&edit_count.to_le_bytes());
        for (&(cx, cz), map) in &self.edits {
            for (&idx, &id) in map {
                out.extend_from_slice(&cx.to_le_bytes());
                out.extend_from_slice(&cz.to_le_bytes());
                out.extend_from_slice(&idx.to_le_bytes());
                out.push(id);
            }
        }
        player.write(&mut out);
        out.extend_from_slice(&(mobs.len() as u32).to_le_bytes());
        for m in mobs {
            m.write(&mut out);
        }
        // furnaces (MCR3)
        out.extend_from_slice(&(self.furnaces.len() as u32).to_le_bytes());
        for (&(x, y, z), state) in &self.furnaces {
            out.extend_from_slice(&x.to_le_bytes());
            out.extend_from_slice(&y.to_le_bytes());
            out.extend_from_slice(&z.to_le_bytes());
            state.write(&mut out);
        }
        // chests (MCR4)
        out.extend_from_slice(&(self.chests.len() as u32).to_le_bytes());
        for (&(x, y, z), state) in &self.chests {
            out.extend_from_slice(&x.to_le_bytes());
            out.extend_from_slice(&y.to_le_bytes());
            out.extend_from_slice(&z.to_le_bytes());
            state.write(&mut out);
        }
        // levers switched on (MCR5): dust/lamp/door states are derived and recomputed on load
        let mut levers: Vec<&(i32, i32, i32)> = self.levers_on.iter().collect();
        levers.sort();
        out.extend_from_slice(&(levers.len() as u32).to_le_bytes());
        for &&(x, y, z) in &levers {
            out.extend_from_slice(&x.to_le_bytes());
            out.extend_from_slice(&y.to_le_bytes());
            out.extend_from_slice(&z.to_le_bytes());
        }
        // the alternate dimension (edits + levers only; spawn + block ids carry its state)
        match other {
            Some(o) => {
                out.push(1);
                for v in [o.spawn.x, o.spawn.y, o.spawn.z] {
                    out.extend_from_slice(&v.to_le_bytes());
                }
                let mut edit_count: u32 = 0;
                for map in o.edits.values() {
                    edit_count += map.len() as u32;
                }
                out.extend_from_slice(&edit_count.to_le_bytes());
                for (&(cx, cz), map) in &o.edits {
                    for (&idx, &id) in map {
                        out.extend_from_slice(&cx.to_le_bytes());
                        out.extend_from_slice(&cz.to_le_bytes());
                        out.extend_from_slice(&idx.to_le_bytes());
                        out.push(id);
                    }
                }
                let mut olevers: Vec<&(i32, i32, i32)> = o.levers_on.iter().collect();
                olevers.sort();
                out.extend_from_slice(&(olevers.len() as u32).to_le_bytes());
                for &&(x, y, z) in &olevers {
                    out.extend_from_slice(&x.to_le_bytes());
                    out.extend_from_slice(&y.to_le_bytes());
                    out.extend_from_slice(&z.to_le_bytes());
                }
            }
            None => out.push(0),
        }
        // mechanics states (MCR7): main world then the other world
        Self::encode_mechanics(self, &mut out);
        if let Some(o) = other {
            Self::encode_mechanics(o, &mut out);
        }
        // trading state (MCR8): village reputation + villager trade counters
        Self::encode_trading(self, &mut out);
        if let Some(o) = other {
            Self::encode_trading(o, &mut out);
        }
        // observer facing + armed TNT fuses (MCR9): main world then the other world
        Self::encode_tnt_observer(self, &mut out);
        if let Some(o) = other {
            Self::encode_tnt_observer(o, &mut out);
        }
        // autonomous village simulation (trailing section of MCR11; older files end here)
        Self::encode_village_sim(self, &mut out);
        // player backpack (appended after the village section; older files simply end earlier)
        for s in player.backpack.iter() {
            crate::items::write_stack(&mut out, *s);
        }
        // unlocked achievements
        let mut ach: Vec<u32> = self.achievements.iter().copied().collect();
        ach.sort();
        out.extend_from_slice(&(ach.len() as u32).to_le_bytes());
        for a in ach {
            out.extend_from_slice(&a.to_le_bytes());
        }
        // enchantments (optional trailing section tagged 0xEC; omitted when nothing is enchanted)
        let mut pe: Vec<(u8, u16)> = Vec::new();
        for (i, s) in player.inv.slots.iter().enumerate() {
            if let Some(st) = s {
                if st.ench != 0 {
                    pe.push((i as u8, st.ench));
                }
            }
        }
        for (i, s) in player.inv.armor.iter().enumerate() {
            if let Some(st) = s {
                if st.ench != 0 {
                    pe.push(((36 + i) as u8, st.ench));
                }
            }
        }
        let mut be: Vec<(u8, u16)> = Vec::new();
        for (i, s) in player.backpack.iter().enumerate() {
            if let Some(st) = s {
                if st.ench != 0 {
                    be.push((i as u8, st.ench));
                }
            }
        }
        let mut ce: Vec<((i32, i32, i32), u8, u16)> = Vec::new();
        for (&(x, y, z), c) in &self.chests {
            for (i, s) in c.slots.iter().enumerate() {
                if let Some(st) = s {
                    if st.ench != 0 {
                        ce.push(((x, y, z), i as u8, st.ench));
                    }
                }
            }
        }
        ce.sort_by_key(|&(p, i, _)| (p, i));
        let mut fe: Vec<((i32, i32, i32), u8, u16)> = Vec::new();
        for (&(x, y, z), f) in &self.furnaces {
            for (i, s) in [f.input, f.fuel, f.output].iter().enumerate() {
                if let Some(st) = s {
                    if st.ench != 0 {
                        fe.push(((x, y, z), i as u8, st.ench));
                    }
                }
            }
        }
        fe.sort_by_key(|&(p, i, _)| (p, i));
        if !pe.is_empty() || !be.is_empty() || !ce.is_empty() || !fe.is_empty() {
            out.push(0xEC);
            out.extend_from_slice(&(pe.len() as u16).to_le_bytes());
            for (i, e) in pe {
                out.push(i);
                out.extend_from_slice(&e.to_le_bytes());
            }
            out.extend_from_slice(&(be.len() as u16).to_le_bytes());
            for (i, e) in be {
                out.push(i);
                out.extend_from_slice(&e.to_le_bytes());
            }
            out.extend_from_slice(&(ce.len() as u32).to_le_bytes());
            for ((x, y, z), i, e) in ce {
                out.extend_from_slice(&x.to_le_bytes());
                out.extend_from_slice(&y.to_le_bytes());
                out.extend_from_slice(&z.to_le_bytes());
                out.push(i);
                out.extend_from_slice(&e.to_le_bytes());
            }
            out.extend_from_slice(&(fe.len() as u32).to_le_bytes());
            for ((x, y, z), i, e) in fe {
                out.extend_from_slice(&x.to_le_bytes());
                out.extend_from_slice(&y.to_le_bytes());
                out.extend_from_slice(&z.to_le_bytes());
                out.push(i);
                out.extend_from_slice(&e.to_le_bytes());
            }
        }
        // village contract state (tag 0xED; omitted when no contract exists and none completed)
        if self.quests_completed > 0 || self.active_quest.is_some() {
            out.push(0xED);
            out.extend_from_slice(&self.quests_completed.to_le_bytes());
            if let Some(q) = &self.active_quest {
                out.push(1);
                out.push(q.kind as u8);
                out.extend_from_slice(&q.target.to_le_bytes());
                out.extend_from_slice(&q.need.to_le_bytes());
                out.extend_from_slice(&q.progress.to_le_bytes());
                out.extend_from_slice(&q.reward_item.to_le_bytes());
                out.push(q.reward_count);
            } else {
                out.push(0);
            }
        }
        // planted crop growth timers (tag 0xEE; omitted when no crops are growing)
        if !self.crop_growth.is_empty() {
            out.push(0xEE);
            let mut keys: Vec<(i32, i32, i32)> = self.crop_growth.keys().copied().collect();
            keys.sort();
            out.extend_from_slice(&(keys.len() as u32).to_le_bytes());
            for k in keys {
                out.extend_from_slice(&k.0.to_le_bytes());
                out.extend_from_slice(&k.1.to_le_bytes());
                out.extend_from_slice(&k.2.to_le_bytes());
                out.extend_from_slice(&self.crop_growth[&k].to_le_bytes());
            }
        }
        // equipped accessories (tag 0xEF; omitted when nothing is equipped)
        if player.inv.accessories.iter().any(|s| s.is_some()) {
            out.push(0xEF);
            for s in player.inv.accessories.iter() {
                crate::items::write_stack(&mut out, *s);
            }
        }
        // socketed runes (tag 0xF0; omitted when none are equipped)
        if player.inv.runes.iter().any(|s| s.is_some()) {
            out.push(0xF0);
            for s in player.inv.runes.iter() {
                crate::items::write_stack(&mut out, *s);
            }
        }
        // character level, xp and skills (tag 0xF1; omitted when still level 0 with no perks)
        if player.level > 0 || player.skill_points > 0 || player.xp > 0.0 || player.skills.iter().any(|&v| v > 0) {
            out.push(0xF1);
            out.extend_from_slice(&player.level.to_le_bytes());
            out.extend_from_slice(&player.xp.to_le_bytes());
            out.extend_from_slice(&player.skill_points.to_le_bytes());
            for s in player.skills {
                out.push(s);
            }
        }
        // conveyor belt facings (tag 0xF2; omitted when no belts exist)
        if !self.conveyors.is_empty() {
            out.push(0xF2);
            let mut keys: Vec<(i32, i32, i32)> = self.conveyors.keys().copied().collect();
            keys.sort();
            out.extend_from_slice(&(keys.len() as u32).to_le_bytes());
            for k in keys {
                out.extend_from_slice(&k.0.to_le_bytes());
                out.extend_from_slice(&k.1.to_le_bytes());
                out.extend_from_slice(&k.2.to_le_bytes());
                out.push(self.conveyors[&k] % 4);
            }
        }
        // winter-frozen surface water cells (tag 0xF3; omitted when nothing is frozen)
        if !self.frozen_ice.is_empty() {
            out.push(0xF3);
            let mut keys: Vec<(i32, i32, i32)> = self.frozen_ice.iter().copied().collect();
            keys.sort();
            out.extend_from_slice(&(keys.len() as u32).to_le_bytes());
            for k in keys {
                out.extend_from_slice(&k.0.to_le_bytes());
                out.extend_from_slice(&k.1.to_le_bytes());
                out.extend_from_slice(&k.2.to_le_bytes());
            }
        }
        // logic gates + toggle switch state (tag 0xF4; omitted when none exist)
        if !self.gates.is_empty() || !self.toggles.is_empty() {
            out.push(0xF4);
            let mut gkeys: Vec<(i32, i32, i32)> = self.gates.keys().copied().collect();
            gkeys.sort();
            out.extend_from_slice(&(gkeys.len() as u32).to_le_bytes());
            for k in gkeys {
                out.extend_from_slice(&k.0.to_le_bytes());
                out.extend_from_slice(&k.1.to_le_bytes());
                out.extend_from_slice(&k.2.to_le_bytes());
                out.push(self.gates[&k] % 4);
            }
            let mut tkeys: Vec<(i32, i32, i32)> = self.toggles.keys().copied().collect();
            tkeys.sort();
            out.extend_from_slice(&(tkeys.len() as u32).to_le_bytes());
            for k in tkeys {
                out.extend_from_slice(&k.0.to_le_bytes());
                out.extend_from_slice(&k.1.to_le_bytes());
                out.extend_from_slice(&k.2.to_le_bytes());
                let (f, outv, last) = self.toggles[&k];
                out.push(f % 4);
                out.push(if outv { 1 } else { 0 });
                out.push(if last { 1 } else { 0 });
            }
        }
        out
    }

    fn encode_village_sim(w: &World, out: &mut Vec<u8>) {
        let mut keys: Vec<(i32, i32)> = w.village_stock.keys().copied().collect();
        keys.sort();
        out.extend_from_slice(&(keys.len() as u32).to_le_bytes());
        for k in keys {
            let s = w.village_stock[&k];
            out.extend_from_slice(&k.0.to_le_bytes());
            out.extend_from_slice(&k.1.to_le_bytes());
            for v in [s.wood, s.planks, s.cobble, s.coal, s.iron_ore, s.iron, s.food, s.wool, s.herbs] {
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        for map in [&w.village_extra, &w.village_built] {
            let mut items: Vec<((i32, i32), u32)> = map.iter().map(|(&k, &v)| (k, v)).collect();
            items.sort();
            out.extend_from_slice(&(items.len() as u32).to_le_bytes());
            for (k, v) in items {
                out.extend_from_slice(&k.0.to_le_bytes());
                out.extend_from_slice(&k.1.to_le_bytes());
                out.extend_from_slice(&v.to_le_bytes());
            }
        }
        let mut bkeys: Vec<(i32, i32)> = w.village_blueprints.keys().copied().collect();
        bkeys.sort();
        out.extend_from_slice(&(bkeys.len() as u32).to_le_bytes());
        for k in bkeys {
            out.extend_from_slice(&k.0.to_le_bytes());
            out.extend_from_slice(&k.1.to_le_bytes());
            let blocks = &w.village_blueprints[&k];
            out.extend_from_slice(&(blocks.len() as u32).to_le_bytes());
            for &(x, y, z, id) in blocks {
                out.extend_from_slice(&x.to_le_bytes());
                out.extend_from_slice(&y.to_le_bytes());
                out.extend_from_slice(&z.to_le_bytes());
                out.push(id);
            }
        }
    }

    pub fn encode_save(&self, player: &crate::player::PlayerSave, mobs: &[crate::mobs::MobSave]) -> Vec<u8> {
        self.encode_save6(player, mobs, None)
    }

    pub fn save_with_nether(
        &self,
        path: &str,
        player: &crate::player::PlayerSave,
        mobs: &[crate::mobs::MobSave],
        other: Option<&World>,
    ) -> std::io::Result<()> {
        let out = self.encode_save6(player, mobs, other);
        fs::write(path, out)
    }

    pub fn load(path: &str) -> Option<(World, crate::player::PlayerSave, Vec<crate::mobs::MobSave>)> {
        let (world, player, mobs, _other) = Self::load_full(path)?;
        Some((world, player, mobs))
    }

    pub fn load_full(path: &str) -> Option<(World, crate::player::PlayerSave, Vec<crate::mobs::MobSave>, Option<World>)> {
        let mut data = Vec::new();
        fs::File::open(path).ok()?.read_to_end(&mut data).ok()?;
        let mut r = Cursor { data: &data, pos: 0 };
        let magic = r.take(4)?;
        let is_mcr11 = magic == b"MCRB";
        let is_mcr10 = magic == b"MCRA" || is_mcr11;
        let is_mcr9 = magic == b"MCR9" || is_mcr10;
        let is_mcr8 = magic == b"MCR8" || is_mcr9;
        let is_mcr7 = magic == b"MCR7" || is_mcr8;
        let is_mcr6 = magic == b"MCR6" || is_mcr7;
        let active_dim = if is_mcr6 { Dimension::from_index(r.u8()?) } else { Dimension::Overworld };
        let version = if is_mcr11 {
            7
        } else if is_mcr10 {
            6
        } else if is_mcr6 {
            5
        } else if magic == b"MCR5" {
            5
        } else if magic == b"MCR4" {
            4
        } else if magic == b"MCR3" {
            3
        } else if magic == b"MCR2" {
            2
        } else if magic == b"MCR1" {
            1
        } else {
            return None;
        };
        let seed = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
        let time = f64::from_le_bytes(r.take(8)?.try_into().ok()?);
        let sx = f32::from_le_bytes(r.take(4)?.try_into().ok()?);
        let sy = f32::from_le_bytes(r.take(4)?.try_into().ok()?);
        let sz = f32::from_le_bytes(r.take(4)?.try_into().ok()?);
        let edit_count = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
        let mut edits: HashMap<(i32, i32), HashMap<u16, u8>> = HashMap::new();
        for _ in 0..edit_count {
            let cx = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
            let cz = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
            let idx = u16::from_le_bytes(r.take(2)?.try_into().ok()?);
            let id = r.take(1)?[0];
            if (idx as usize) < CHUNK_SIZE * CHUNK_SIZE * WORLD_HEIGHT {
                edits.entry((cx, cz)).or_default().insert(idx, id);
            }
        }
        let mut player = crate::player::PlayerSave::read(&mut r, version)?;
        let mut mobs = Vec::new();
        if version >= 2 {
            let count = u32::from_le_bytes(r.take(4)?.try_into().ok()?).min(256);
            for _ in 0..count {
                match crate::mobs::MobSave::read(&mut r) {
                    Some(m) => mobs.push(m),
                    None => break,
                }
            }
        }
        let mut furnaces = HashMap::new();
        if version >= 3 {
            if let Some(cnt) = r.take(4) {
                let count = u32::from_le_bytes(cnt.try_into().ok()?).min(4096);
                for _ in 0..count {
                    let x = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let y = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let z = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    match FurnaceState::read(&mut r) {
                        Some(st) => {
                            furnaces.insert((x, y, z), st);
                        }
                        None => break,
                    }
                }
            }
        }
        let mut chests = HashMap::new();
        if version >= 4 {
            if let Some(cnt) = r.take(4) {
                let count = u32::from_le_bytes(cnt.try_into().ok()?).min(4096);
                for _ in 0..count {
                    let x = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let y = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let z = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    match ChestState::read(&mut r) {
                        Some(st) => {
                            chests.insert((x, y, z), st);
                        }
                        None => break,
                    }
                }
            }
        }
        let mut levers_on: HashSet<(i32, i32, i32)> = HashSet::new();
        if version >= 5 {
            if let Some(cnt) = r.take(4) {
                let count = u32::from_le_bytes(cnt.try_into().ok()?).min(4096);
                for _ in 0..count {
                    let x = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let y = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let z = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    levers_on.insert((x, y, z));
                }
            }
        }
        let mut world = World::new_with_dimension(seed, active_dim);
        world.time = time.rem_euclid(DAY_LENGTH);
        world.spawn = Vec3::new(sx, sy, sz);
        world.edits = edits;
        world.furnaces = furnaces;
        world.chests = chests;
        world.levers_on = levers_on;
        world.rebuild_redstone_state();
        let mut other: Option<World> = None;
        if is_mcr6 {
            let flag = r.u8()?;
            if flag != 0 {
                let osx = r.f32()?;
                let osy = r.f32()?;
                let osz = r.f32()?;
                let ocount = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let mut oedits: HashMap<(i32, i32), HashMap<u16, u8>> = HashMap::new();
                for _ in 0..ocount {
                    let cx = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let cz = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let idx = u16::from_le_bytes(r.take(2)?.try_into().ok()?);
                    let id = r.take(1)?[0];
                    if (idx as usize) < CHUNK_SIZE * CHUNK_SIZE * WORLD_HEIGHT {
                        oedits.entry((cx, cz)).or_default().insert(idx, id);
                    }
                }
                let lcount = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let mut olevers: HashSet<(i32, i32, i32)> = HashSet::new();
                for _ in 0..lcount {
                    let x = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let y = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let z = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    olevers.insert((x, y, z));
                }
                let odim = if active_dim == Dimension::Overworld { Dimension::Nether } else { Dimension::Overworld };
                let mut ow = World::new_with_dimension(seed, odim);
                ow.spawn = Vec3::new(osx, osy, osz);
                ow.edits = oedits;
                ow.levers_on = olevers;
                ow.rebuild_redstone_state();
                other = Some(ow);
            }
        }
        if is_mcr7 {
            // piston + repeater state: main world, then the other world (if present)
            let mut read_mechanics = |w: &mut World, r: &mut Cursor| -> Option<()> {
                let pcount = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
                for _ in 0..pcount {
                    let x = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let y = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let z = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let dir = r.u8()?;
                    let ext = r.u8()? != 0;
                    w.pistons.insert((x, y, z), PistonState { dir: dir % 6, extended: ext });
                }
                let rcount = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
                for _ in 0..rcount {
                    let x = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let y = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let z = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let facing = r.u8()? % 4;
                    let delay = r.u8()?.clamp(1, 4);
                    let output = r.u8()? != 0;
                    w.repeaters.insert((x, y, z), RepeaterState { facing, delay, output, pending: None, timer: 0.0 });
                }
                if !w.pistons.is_empty() || !w.repeaters.is_empty() {
                    w.redstone_dirty = true;
                }
                Some(())
            };
            read_mechanics(&mut world, &mut r)?;
            if let Some(ow) = other.as_mut() {
                read_mechanics(ow, &mut r)?;
            }
        }
        if is_mcr8 {
            let mut read_trading = |w: &mut World, r: &mut Cursor| -> Option<()> {
                let rcount = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
                for _ in 0..rcount.min(4096) {
                    let rx = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let rz = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let val = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    w.reputation.insert((rx, rz), val.clamp(-crate::villagers::REP_CAP, crate::villagers::REP_CAP));
                }
                let tcount = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
                for _ in 0..tcount.min(8192) {
                    let rx = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let rz = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let vi = r.u8()?;
                    let oi = r.u8()?;
                    let uses = r.u8()?;
                    let demand = r.u8()?;
                    w.trade_states.insert((rx, rz, vi, oi), (uses, demand.min(crate::villagers::MAX_DEMAND)));
                }
                Some(())
            };
            read_trading(&mut world, &mut r)?;
            if let Some(ow) = other.as_mut() {
                read_trading(ow, &mut r)?;
            }
        }
        if is_mcr9 {
            let mut read_tnt_observer = |w: &mut World, r: &mut Cursor| -> Option<()> {
                let ocount = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
                for _ in 0..ocount.min(4096) {
                    let x = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let y = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let z = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let dir = r.u8()? % 6;
                    w.observers.insert((x, y, z), ObserverState { dir, pulse: 0.0 });
                }
                let fcount = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
                for _ in 0..fcount.min(4096) {
                    let x = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let y = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let z = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let fuse = f32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    w.tnt_fuses.insert((x, y, z), fuse.clamp(0.05, 60.0));
                }
                Some(())
            };
            read_tnt_observer(&mut world, &mut r)?;
            if let Some(ow) = other.as_mut() {
                read_tnt_observer(ow, &mut r)?;
            }
        }
        // optional trailing village simulation section (new MCR11 saves only)
        if r.pos < data.len() {
            let read_village_sim = |w: &mut World, r: &mut Cursor| -> Option<()> {
                let scount = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
                for _ in 0..scount.min(4096) {
                    let rx = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let rz = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let mut f = [0u32; 9];
                    for slot in f.iter_mut() {
                        *slot = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    }
                    w.village_stock.insert(
                        (rx, rz),
                        VillageStock {
                            wood: f[0].min(1_000_000),
                            planks: f[1].min(1_000_000),
                            cobble: f[2].min(1_000_000),
                            coal: f[3].min(1_000_000),
                            iron_ore: f[4].min(1_000_000),
                            iron: f[5].min(1_000_000),
                            food: f[6].min(1_000_000),
                            wool: f[7].min(1_000_000),
                            herbs: f[8].min(1_000_000),
                        },
                    );
                }
                for which in 0..2 {
                    let n = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    for _ in 0..n.min(4096) {
                        let rx = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                        let rz = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                        let val = u32::from_le_bytes(r.take(4)?.try_into().ok()?).min(64);
                        if which == 0 {
                            w.village_extra.insert((rx, rz), val);
                        } else {
                            w.village_built.insert((rx, rz), val);
                        }
                    }
                }
                let bcount = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
                for _ in 0..bcount.min(512) {
                    let rx = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let rz = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    let blen = u32::from_le_bytes(r.take(4)?.try_into().ok()?) as usize;
                    if blen > 4096 {
                        return None;
                    }
                    let mut blocks = Vec::with_capacity(blen);
                    for _ in 0..blen {
                        let x = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                        let y = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                        let z = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                        let id = r.u8()?;
                        if id >= BLOCK_COUNT as u8 {
                            return None;
                        }
                        blocks.push((x, y, z, id));
                    }
                    w.village_blueprints.insert((rx, rz), blocks);
                }
                Some(())
            };
            read_village_sim(&mut world, &mut r)?;
        }
        // optional trailing player backpack (9 stacks, 5 bytes each)
        if r.pos + 9 * 5 <= data.len() {
            let mut bp: [Option<crate::items::ItemStack>; 9] = [None; 9];
            let mut ok = true;
            for slot in bp.iter_mut() {
                match crate::items::read_stack(&mut r) {
                    Some(st) => *slot = st,
                    None => { ok = false; break; }
                }
            }
            if ok {
                player.backpack = bp;
            }
        }
        // optional unlocked achievements after the backpack
        if r.pos + 4 <= data.len() {
            if let Some(cnt) = r.take(4).and_then(|b| <[u8; 4]>::try_from(b).ok()) {
                let n = u32::from_le_bytes(cnt).min(256);
                for _ in 0..n {
                    if let Some(b) = r.take(4).and_then(|b| <[u8; 4]>::try_from(b).ok()) {
                        let idx = u32::from_le_bytes(b);
                        if (idx as usize) < crate::achievements::LIST.len() {
                            world.achievements.insert(idx);
                        }
                    } else {
                        break;
                    }
                }
            }
        }
        // optional trailing enchantments section (tag 0xEC); older saves simply end earlier
        if r.pos < data.len() && data[r.pos] == 0xEC {
            r.pos += 1;
            {
                {
                    let pn = u16::from_le_bytes(r.take(2)?.try_into().ok()?) as usize;
                    for _ in 0..pn.min(64) {
                        let idx = r.take(1)?[0] as usize;
                        let e = u16::from_le_bytes(r.take(2)?.try_into().ok()?) & 0xFFFF;
                        if idx < 36 {
                            if let Some(st) = player.inv.slots[idx].as_mut() {
                                st.ench = e;
                            }
                        } else if idx < 40 {
                            if let Some(st) = player.inv.armor[idx - 36].as_mut() {
                                st.ench = e;
                            }
                        }
                    }
                    let bn = u16::from_le_bytes(r.take(2)?.try_into().ok()?) as usize;
                    for _ in 0..bn.min(16) {
                        let idx = r.take(1)?[0] as usize;
                        let e = u16::from_le_bytes(r.take(2)?.try_into().ok()?) & 0xFFFF;
                        if idx < 9 {
                            if let Some(st) = player.backpack[idx].as_mut() {
                                st.ench = e;
                            }
                        }
                    }
                    let cn = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    for _ in 0..cn.min(4096) {
                        let x = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                        let y = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                        let z = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                        let idx = r.take(1)?[0] as usize;
                        let e = u16::from_le_bytes(r.take(2)?.try_into().ok()?) & 0xFFFF;
                        if let Some(c) = world.chests.get_mut(&(x, y, z)) {
                            if idx < 27 {
                                if let Some(st) = c.slots[idx].as_mut() {
                                    st.ench = e;
                                }
                            }
                        }
                    }
                    let fn_ = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
                    for _ in 0..fn_.min(4096) {
                        let x = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                        let y = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                        let z = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                        let idx = r.take(1)?[0] as usize;
                        let e = u16::from_le_bytes(r.take(2)?.try_into().ok()?) & 0xFFFF;
                        if let Some(f) = world.furnaces.get_mut(&(x, y, z)) {
                            let slot = match idx {
                                0 => &mut f.input,
                                1 => &mut f.fuel,
                                _ => &mut f.output,
                            };
                            if let Some(st) = slot.as_mut() {
                                st.ench = e;
                            }
                        }
                    }
                }
            }
        }
        // optional trailing village contract section (tag 0xED)
        if r.pos < data.len() && data[r.pos] == 0xED {
            r.pos += 1;
            let done = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
            world.quests_completed = done.min(1_000_000);
            let has = r.take(1)?[0] != 0;
            if has {
                let kind = match r.take(1)?[0] {
                    1 => crate::quests::QuestKind::Hunt,
                    _ => crate::quests::QuestKind::Collect,
                };
                let target = u16::from_le_bytes(r.take(2)?.try_into().ok()?);
                let need = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let progress = u32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let reward_item = u16::from_le_bytes(r.take(2)?.try_into().ok()?);
                let reward_count = r.take(1)?[0];
                world.active_quest = Some(crate::quests::ActiveQuest {
                    kind,
                    target,
                    need: need.max(1),
                    progress,
                    reward_item,
                    reward_count: reward_count.max(1),
                });
            }
        }
        // optional trailing crop growth section (tag 0xEE)
        if r.pos < data.len() && data[r.pos] == 0xEE {
            r.pos += 1;
            let n = u32::from_le_bytes(r.take(4)?.try_into().ok()?).min(100_000);
            for _ in 0..n {
                let x = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let y = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let z = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let g = f32::from_le_bytes(r.take(4)?.try_into().ok()?);
                world.crop_growth.insert((x, y, z), g.clamp(0.0, 60.0));
            }
        }
        // optional trailing accessories section (tag 0xEF): 4 equipped slots
        if r.pos < data.len() && data[r.pos] == 0xEF {
            r.pos += 1;
            let mut acc: [Option<crate::items::ItemStack>; 4] = [None; 4];
            let mut ok = true;
            for slot in acc.iter_mut() {
                match crate::items::read_stack(&mut r) {
                    Some(st) => *slot = st,
                    None => { ok = false; break; }
                }
            }
            if ok {
                player.inv.accessories = acc;
            }
        }
        // optional trailing rune section (tag 0xF0): 3 socketed rune slots
        if r.pos < data.len() && data[r.pos] == 0xF0 {
            r.pos += 1;
            let mut runes: [Option<crate::items::ItemStack>; 3] = [None; 3];
            let mut ok = true;
            for slot in runes.iter_mut() {
                match crate::items::read_stack(&mut r) {
                    Some(st) => *slot = st,
                    None => { ok = false; break; }
                }
            }
            if ok {
                player.inv.runes = runes;
            }
        }
        // optional trailing skills section (tag 0xF1): level, xp, points and perk levels
        if r.pos < data.len() && data[r.pos] == 0xF1 {
            r.pos += 1;
            player.level = u32::from_le_bytes(r.take(4)?.try_into().ok()?).min(99);
            player.xp = f32::from_le_bytes(r.take(4)?.try_into().ok()?).clamp(0.0, 100_000.0);
            player.skill_points = u32::from_le_bytes(r.take(4)?.try_into().ok()?).min(1000);
            let mut skills = [0u8; crate::player::SKILL_COUNT];
            for s in skills.iter_mut() {
                *s = r.take(1)?[0].min(crate::player::SKILL_MAX);
            }
            player.skills = skills;
        }
        // optional trailing conveyor section (tag 0xF2)
        if r.pos < data.len() && data[r.pos] == 0xF2 {
            r.pos += 1;
            let n = u32::from_le_bytes(r.take(4)?.try_into().ok()?).min(100_000);
            for _ in 0..n {
                let x = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let y = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let z = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let facing = r.take(1)?[0] % 4;
                world.conveyors.insert((x, y, z), facing);
            }
        }
        // optional trailing frozen-ice section (tag 0xF3)
        if r.pos < data.len() && data[r.pos] == 0xF3 {
            r.pos += 1;
            let n = u32::from_le_bytes(r.take(4)?.try_into().ok()?).min(100_000);
            for _ in 0..n {
                let x = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let y = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let z = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                world.frozen_ice.insert((x, y, z));
            }
        }
        // optional trailing gates/toggles section (tag 0xF4)
        if r.pos < data.len() && data[r.pos] == 0xF4 {
            r.pos += 1;
            let gn = u32::from_le_bytes(r.take(4)?.try_into().ok()?).min(100_000);
            for _ in 0..gn {
                let x = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let y = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let z = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let facing = r.take(1)?[0] % 4;
                world.gates.insert((x, y, z), facing);
            }
            let tn = u32::from_le_bytes(r.take(4)?.try_into().ok()?).min(100_000);
            for _ in 0..tn {
                let x = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let y = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let z = i32::from_le_bytes(r.take(4)?.try_into().ok()?);
                let f = r.take(1)?[0] % 4;
                let outv = r.take(1)?[0] != 0;
                let last = r.take(1)?[0] != 0;
                world.toggles.insert((x, y, z), (f, outv, last));
            }
        }
        if !is_mcr11 {
            // legacy saves used item ids 100..153 which now overlap the block registry
            fn mig(s: &mut Option<crate::items::ItemStack>) {
                if let Some(st) = s.as_mut() {
                    st.id = crate::items::migrate_legacy_item_id(st.id);
                }
            }
            for s in player.inv.slots.iter_mut() {
                mig(s);
            }
            for s in player.inv.armor.iter_mut() {
                mig(s);
            }
            let migrate_world = |w: &mut World| {
                for (_, f) in w.furnaces.iter_mut() {
                    mig(&mut f.input);
                    mig(&mut f.fuel);
                    mig(&mut f.output);
                }
                for (_, c) in w.chests.iter_mut() {
                    for s in c.slots.iter_mut() {
                        mig(s);
                    }
                }
            };
            migrate_world(&mut world);
            if let Some(ow) = other.as_mut() {
                migrate_world(ow);
            }
        }
        Some((world, player, mobs, other))
    }

    /// Seasonal freeze/thaw near (cx, cy, cz): winter slowly freezes exposed water surfaces
    /// into ice (tracked in `frozen_ice`); spring/summer thaw the tracked cells back to water.
    /// Returns changed (position, new block) pairs for network sync/particles.
    pub fn tick_seasonal_ice(&mut self, cx: i32, cy: i32, cz: i32, radius: i32) -> Vec<((i32, i32, i32), u8)> {
        let mut changes = Vec::new();
        if self.dimension != Dimension::Overworld {
            return changes;
        }
        match self.season() {
            Season::Winter => {
                let mut freeze = Vec::new();
                for z in (cz - radius)..=(cz + radius) {
                    for x in (cx - radius)..=(cx + radius) {
                        if !self.is_loaded(x, z) {
                            continue;
                        }
                        for y in (cy - 4)..=(cy + 4) {
                            if self.get_block(x, y, z) == WATER && self.get_block(x, y + 1, z) == AIR {
                                let h = hash2(x, z.wrapping_add(y * 31), self.seed.wrapping_add(0x1CE));
                                if (h % 100) < 9 {
                                    freeze.push((x, y, z));
                                }
                            }
                        }
                    }
                }
                for (x, y, z) in freeze {
                    if self.get_block(x, y, z) == WATER && self.set_block(x, y, z, ICE) {
                        self.frozen_ice.insert((x, y, z));
                        changes.push(((x, y, z), ICE));
                    }
                }
            }
            Season::Spring | Season::Summer => {
                let cells: Vec<(i32, i32, i32)> = self.frozen_ice.iter().copied().collect();
                for (x, y, z) in cells {
                    if self.is_loaded(x, z) && self.get_block(x, y, z) == ICE {
                        if self.set_block(x, y, z, WATER) {
                            changes.push(((x, y, z), WATER));
                        }
                    }
                    self.frozen_ice.remove(&(x, y, z));
                }
            }
            _ => {}
        }
        changes
    }

    /// Planted crops grow through three stages on a timer, sped or slowed by the season,
    /// daylight and whether they still stand on farmland. Returns (pos, new block) changes.
    pub fn tick_crops(&mut self, dt: f32) -> Vec<((i32, i32, i32), u8)> {
        let mut changes = Vec::new();
        if self.crop_growth.is_empty() {
            return changes;
        }
        let stage_secs: f32 = 12.0;
        let season_mult = match self.season() {
            Season::Spring => 1.15,
            Season::Summer => 1.25,
            Season::Autumn => 0.75,
            Season::Winter => 0.25,
        };
        let light_mult = 0.55 + 0.45 * self.daylight();
        let weather_mult = match self.weather() {
            Weather::Rain | Weather::Thunder | Weather::Hail => 1.2,
            Weather::Blizzard => 0.5,
            _ => 1.0,
        };
        let mut remove = Vec::new();
        let keys: Vec<(i32, i32, i32)> = self.crop_growth.keys().copied().collect();
        for pos in keys {
            let id = self.get_block(pos.0, pos.1, pos.2);
            if !crate::block::is_crop(id) || crate::block::crop_stage(id) >= 2 {
                remove.push(pos);
                continue;
            }
            let on_farm = self.get_block(pos.0, pos.1 - 1, pos.2) == FARMLAND;
            let rate = if on_farm { 1.0 } else { 0.25 };
            let mut advance = false;
            if let Some(g) = self.crop_growth.get_mut(&pos) {
                *g += dt * season_mult * light_mult * rate * weather_mult;
                if *g >= stage_secs {
                    *g = 0.0;
                    advance = true;
                }
            }
            if advance {
                if let Some(next) = crate::block::crop_next(id) {
                    let _ = self.set_block(pos.0, pos.1, pos.2, next);
                    changes.push((pos, next));
                    if crate::block::crop_stage(next) >= 2 {
                        remove.push(pos);
                    }
                }
            }
        }
        for pos in remove {
            self.crop_growth.remove(&pos);
        }
        changes
    }

    /// Sun direction for the current time of day (unit vector pointing to the sun).
    pub fn force_weather(&mut self, w: Option<Weather>) {
        self.weather_forced = w;
    }

    /// Season of the current Overworld day: 4-day seasons in a 16-day year, derived from the
    /// world clock (so it saves/loads and syncs automatically).
    pub fn season_index(&self) -> u8 {
        let days = (self.time / DAY_LENGTH).floor() as i64;
        (days.div_euclid(SEASON_DAYS as i64).rem_euclid(4)) as u8
    }
    pub fn season(&self) -> Season {
        Season::from_index(self.season_index())
    }
    /// Progress within the current season, 0..1.
    pub fn season_progress(&self) -> f32 {
        let s = SEASON_DAYS as f64;
        ((self.time / DAY_LENGTH).rem_euclid(s) / s) as f32
    }
    /// Full 16-day years elapsed since world start.
    pub fn year_count(&self) -> u32 {
        let days = (self.time / DAY_LENGTH).floor() as i64;
        (days / (SEASON_DAYS as i64 * 4)).max(0) as u32
    }
    pub fn is_foggy(&self) -> bool {
        self.dimension == Dimension::Overworld && self.weather() == Weather::Fog
    }
    pub fn is_blizzard(&self) -> bool {
        self.dimension == Dimension::Overworld && self.weather() == Weather::Blizzard
    }
    pub fn is_hail(&self) -> bool {
        self.dimension == Dimension::Overworld && self.weather() == Weather::Hail
    }

    /// Weather for the current time: deterministic 300 s cycles from the seed, weighted by the
    /// season (spring rain, sunny summer, foggy autumn, snowy/foggy winter), or the override.
    pub fn weather(&self) -> Weather {
        if let Some(w) = self.weather_forced {
            return w;
        }
        if self.dimension != Dimension::Overworld {
            return Weather::Clear;
        }
        let cycle = (self.time / WEATHER_PERIOD).floor() as i32;
        let h = hash2(cycle, 7, self.seed.wrapping_add(31337)) % 10;
        match self.season() {
            Season::Spring => match h {
                0 => Weather::Thunder,
                1..=3 => Weather::Rain,
                4 => Weather::Hail,
                _ => Weather::Clear,
            },
            Season::Summer => match h {
                0 => Weather::Thunder,
                1..=2 => Weather::Rain,
                3 => Weather::Hail,
                _ => Weather::Clear,
            },
            Season::Autumn => match h {
                0 => Weather::Thunder,
                1..=3 => Weather::Rain,
                4 => Weather::Fog,
                _ => Weather::Clear,
            },
            Season::Winter => match h {
                0 => Weather::Thunder,
                1..=3 => Weather::Rain,
                4..=5 => Weather::Fog,
                6..=7 => Weather::Blizzard,
                _ => Weather::Clear,
            },
        }
    }

    /// Precipitation strength 0..1 with a 20 s ramp at the edges of each weather cycle.
    pub fn precipitation_intensity(&self) -> f32 {
        if self.dimension != Dimension::Overworld {
            return 0.0;
        }
        match self.weather() {
            Weather::Clear | Weather::Fog => 0.0,
            _ => {
                let period = WEATHER_PERIOD as f32;
                let t_in = self.time.rem_euclid(WEATHER_PERIOD) as f32;
                let edge = t_in.min(period - t_in);
                (edge / 20.0).clamp(0.0, 1.0)
            }
        }
    }

    /// What falls from the sky at (x, z): none in dry biomes or the Nether, snow in cold biomes.
    pub fn precip_at(&self, x: i32, z: i32) -> Precip {
        let weather = self.weather();
        if self.dimension != Dimension::Overworld
            || matches!(weather, Weather::Clear | Weather::Fog)
        {
            return Precip::None;
        }
        let winter = self.season() == Season::Winter;
        let biome = self.column_info(x, z).biome;
        if matches!(biome, Biome::Desert | Biome::Badlands | Biome::Savanna | Biome::VolcanicWastes) {
            return Precip::None;
        }
        if weather == Weather::Blizzard {
            return Precip::Snow;
        }
        match biome {
            Biome::Snowy | Biome::Taiga | Biome::FrozenOcean | Biome::Glacier => Precip::Snow,
            _ => {
                if weather == Weather::Hail || !winter {
                    Precip::Rain
                } else {
                    Precip::Snow
                }
            }
        }
    }

    /// Lightning impact at the surface of (x, z): ignites a fire on top when possible.
    /// Returns the impact cell (top solid + 1) for entity damage.
    pub fn strike_lightning(&mut self, x: i32, z: i32) -> Option<(i32, i32, i32)> {
        if self.dimension != Dimension::Overworld || !self.is_loaded(x, z) {
            return None;
        }
        if self.precip_at(x, z) == Precip::None {
            return None;
        }
        let top = self.highest_solid(x, z)?;
        let y = top + 1;
        if !(1..WORLD_HEIGHT as i32).contains(&y) {
            return None;
        }
        let _ = self.ignite_at(x, y, z, (x, top, z));
        Some((x, y, z))
    }

    pub fn sun_dir(&self) -> Vec3 {
        if self.dimension == Dimension::Nether {
            return Vec3::new(0.0, -1.0, 0.0);
        }
        if self.dimension == Dimension::End {
            return Vec3::new(0.35, 0.72, 0.2).normalize();
        }
        if self.dimension == Dimension::Aether {
            return Vec3::new(0.25, 0.85, 0.35).normalize();
        }
        let a = (self.time / DAY_LENGTH) as f32 * std::f32::consts::TAU;
        Vec3::new(a.cos(), a.sin(), 0.28).normalize()
    }

    /// 0 at night, 1 at full day. The Nether is always dim (no sun).
    pub fn daylight(&self) -> f32 {
        if self.dimension == Dimension::Nether {
            return 0.25;
        }
        if self.dimension == Dimension::End {
            return 0.32;
        }
        if self.dimension == Dimension::Aether {
            return 0.95;
        }
        let s = self.sun_dir().y;
        smoothstep(-0.12, 0.22, s)
    }
}

pub struct Cursor<'a> {
    pub data: &'a [u8],
    pub pos: usize,
}

impl<'a> Cursor<'a> {
    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(n)?;
        if end > self.data.len() {
            return None;
        }
        let s = &self.data[self.pos..end];
        self.pos = end;
        Some(s)
    }
    pub fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    pub fn f32(&mut self) -> Option<f32> {
        Some(f32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn biome_variety_exists() {
        let w = World::new(20261214);
        let mut set = HashSet::new();
        let mut counts: HashMap<&'static str, u32> = HashMap::new();
        for z in (-3000..=3000).step_by(48) {
            for x in (-3000..=3000).step_by(48) {
                let b = w.column_info(x, z).biome;
                set.insert(b);
                *counts.entry(b.name()).or_default() += 1;
            }
        }
        assert!(set.len() >= 8, "too few biomes: {} ({:?})", set.len(), set);
        // no single biome should dominate everything
        let total: u32 = counts.values().sum();
        for (name, c) in &counts {
            assert!((*c as f32) < 0.6 * total as f32, "biome {name} dominates world: {c}/{total}");
        }
    }

    #[test]
    fn biome_distribution_across_seeds() {
        for seed in [1u32, 42, 20261214, 987654321, 31337] {
            let w = World::new(seed);
            let mut set = HashSet::new();
            let mut counts: HashMap<&'static str, u32> = HashMap::new();
            let mut total = 0u32;
            for z in (-3000..=3000).step_by(64) {
                for x in (-3000..=3000).step_by(64) {
                    let b = w.column_info(x, z).biome;
                    set.insert(b);
                    *counts.entry(b.name()).or_default() += 1;
                    total += 1;
                }
            }
            let mut v: Vec<(&str, u32)> = counts.into_iter().collect();
            v.sort_by_key(|(_, c)| std::cmp::Reverse(*c));
            let top = v[0].1 as f32 / total as f32;
            let summary: Vec<String> = v.iter().map(|(n, c)| format!("{n}:{:.0}%", *c as f32 * 100.0 / total as f32)).collect();
            println!("seed {seed}: {} biomes, top {:.1}% | {}", set.len(), top * 100.0, summary.join(" "));
            assert!(set.len() >= 8, "seed {seed}: only {} biomes", set.len());
            assert!(top < 0.45, "seed {seed}: dominant biome {:.0}%", top * 100.0);
        }
    }

    #[test]
    fn generated_chunks_are_valid() {
        let mut w = World::new(777);
        // generate chunks across several biomes found by sampling
        for cz in (-2..=2).step_by(2) {
            for cx in (-2..=2).step_by(2) {
                w.ensure_chunk(cx, cz);
                let ch = &w.chunks[&(cx, cz)];
                assert!(ch.blocks.iter().all(|&b| (b as usize) < BLOCK_COUNT), "invalid block id in chunk {cx},{cz}");
                assert!(ch.blocks.iter().any(|&b| b != AIR));
            }
        }
        let col = w.column_info(8, 8);
        assert!(col.height > 3 && col.height < WORLD_HEIGHT as i32);
    }

    #[test]
    fn badlands_has_terracotta_strata() {
        let w = World::new(42);
        let mut found = None;
        'outer: for z in (-2500..=2500).step_by(24) {
            for x in (-2500..=2500).step_by(24) {
                let c = w.column_info(x, z);
                if c.biome == Biome::Badlands && c.blend > 0.7 && c.height > 68 {
                    found = Some((x, z));
                    break 'outer;
                }
            }
        }
        let (x, z) = found.expect("no badlands found in sample");
        let mut w2 = World::new(42);
        w2.ensure_chunk(x >> 4, z >> 4);
        let mut terracotta = 0;
        for y in 30..=w2.column_info(x, z).height {
            let id = w2.get_block(x, y, z);
            if matches!(id, TERRA_WHITE | TERRA_ORANGE | TERRA_YELLOW | TERRA_RED | TERRA_BROWN | RED_SAND) {
                terracotta += 1;
            }
        }
        assert!(terracotta >= 5, "expected layered terracotta at {x},{z}, got {terracotta}");
    }

    #[test]
    fn badlands_edge_has_no_cliff() {
        let w = World::new(42);
        // locate a badlands region
        let mut centre = None;
        'find: for z in (-2500..=2500).step_by(24) {
            for x in (-2500..=2500).step_by(24) {
                if w.column_info(x, z).biome == Biome::Badlands {
                    centre = Some((x, z));
                    break 'find;
                }
            }
        }
        let (cx, cz) = centre.expect("no badlands");
        let mut checked = 0;
        let mut worst = 0;
        for z in (cz - 80)..=(cz + 80) {
            for x in (cx - 80)..=(cx + 80) {
                let a = w.column_info(x, z);
                for (dx, dz) in [(1, 0), (0, 1)] {
                    let b = w.column_info(x + dx, z + dz);
                    if a.biome == b.biome {
                        continue;
                    }
                    // only mesa <-> normal land borders; ignore coast/steep mountains there
                    let pair_ok = (a.biome == Biome::Badlands && matches!(b.biome, Biome::Plains | Biome::Forest | Biome::Savanna | Biome::Desert | Biome::Jungle | Biome::CherryGrove | Biome::Taiga))
                        || (b.biome == Biome::Badlands && matches!(a.biome, Biome::Plains | Biome::Forest | Biome::Savanna | Biome::Desert | Biome::Jungle | Biome::CherryGrove | Biome::Taiga));
                    // cliffs created by new ravines cutting across a border are not mesa edges
                    if !pair_ok || a.ravine > 0.05 || b.ravine > 0.05 {
                        continue;
                    }
                    checked += 1;
                    worst = worst.max((a.height - b.height).abs());
                }
            }
        }
        assert!(checked > 0, "no mesa border found to check");
        assert!(worst <= 3, "mesa border cliff too steep: {worst} blocks ({checked} border pairs)");
    }

    #[test]
    fn beach_is_only_near_water() {
        for seed in [1u32, 42, 987654321] {
            let w = World::new(seed);
            let mut beaches = 0;
            for z in (-2500..=2500).step_by(32) {
                for x in (-2500..=2500).step_by(32) {
                    let c = w.column_info(x, z);
                    if c.biome == Biome::Beach {
                        beaches += 1;
                        assert!(w.near_water(x, z), "seed {seed}: inland beach at {x},{z}");
                    }
                }
            }
            assert!(beaches > 0, "seed {seed}: no beaches at all");
        }
    }

    #[test]
    fn snowy_biome_ground_is_snow() {
        let w = World::new(345);
        let mut found = None;
        'outer: for z in (-3000..=3000).step_by(16) {
            for x in (-3000..=3000).step_by(16) {
                let c = w.column_info(x, z);
                if c.biome == Biome::Snowy && c.height > SEA_LEVEL + 2 && c.height < 100 {
                    // make sure it is not a tiny pocket
                    if w.column_info(x + 4, z).biome == Biome::Snowy && w.column_info(x - 4, z).biome == Biome::Snowy {
                        found = Some((x, z, c.height));
                        break 'outer;
                    }
                }
            }
        }
        let (x, z, h) = found.expect("no snowy column");
        let mut w2 = World::new(345);
        w2.ensure_chunk(x >> 4, z >> 4);
        let top = w2.get_block(x, h, z);
        let below = w2.get_block(x, h - 1, z);
        assert!(matches!(top, SNOW | ICE), "top block at snowy {x},{z},{h} is id {top} ({})", def(top).name);
        let _ = below;
    }

    /// A 9x9 stone platform at y = 112 with clear air above it (x,z in 0..9).
    fn water_arena() -> (World, i32) {
        let mut w = World::new(42);
        for dz in -1..=1 {
            for dx in -1..=1 {
                w.ensure_chunk(dx, dz);
            }
        }
        let py = 112;
        for y in py..=(py + 10) {
            for z in 0..9 {
                for x in 0..9 {
                    w.set_block(x, y, z, AIR);
                }
            }
        }
        for z in 0..9 {
            for x in 0..9 {
                w.set_block(x, py, z, STONE);
            }
        }
        (w, py)
    }

    #[test]
    fn water_spreads_seven_blocks_and_recedes() {
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(4, y, 4, WATER);
        w.enqueue_water(4, y, 4);
        w.water_ticks(12);
        assert_eq!(w.get_block(5, y, 4), FLOW1, "adjacent cell must be level 1");
        assert_eq!(w.get_block(6, y, 4), flow_block(2));
        assert_eq!(w.get_block(7, y, 4), flow_block(3));
        assert_eq!(w.get_block(8, y, 4), flow_block(4));
        assert_eq!(w.get_block(2, y, 4), FLOW2);
        assert_eq!(w.get_block(1, y, 4), flow_block(3));
        assert_eq!(w.get_block(0, y, 4), flow_block(4));
        assert_eq!(w.get_block(4, y, 0), flow_block(4));
        assert_eq!(w.get_block(0, y, 0), AIR, "corner distance 8 is out of reach");
        assert_eq!(w.get_block(4, y + 1, 4), AIR, "water must not climb upward");

        // open the platform edge: water pours over the lip and becomes falling water below it
        w.set_block(9, py, 4, AIR);
        w.notify_fluid(9, py, 4);
        w.water_ticks(10);
        assert_eq!(w.get_block(9, y, 4), flow_block(5), "lip cell continues the flow level");
        assert_eq!(w.get_block(9, py, 4), FALLING_WATER, "water falls over the edge");

        // remove the source: everything must drain away
        w.set_block(4, y, 4, AIR);
        w.notify_fluid(4, y, 4);
        w.water_ticks(120);
        let mut remaining = 0;
        for z in 0..10 {
            for x in 0..10 {
                for yy in y..=(py + 4) {
                    if is_water(w.get_block(x, yy, z)) {
                        remaining += 1;
                    }
                }
            }
        }
        assert_eq!(remaining, 0, "water should recede completely after the source is removed");
    }

    #[test]
    fn water_falls_and_spreads_at_the_bottom() {
        let (mut w, py) = water_arena();
        let sy = py + 5;
        // collar around the source so it can only go down (no extra cascades from the sides)
        w.set_block(3, sy, 4, STONE);
        w.set_block(5, sy, 4, STONE);
        w.set_block(4, sy, 3, STONE);
        w.set_block(4, sy, 5, STONE);
        w.set_block(4, sy, 4, WATER);
        w.enqueue_water(4, sy, 4);
        w.water_ticks(20);
        for yy in (py + 1)..sy {
            assert_eq!(w.get_block(4, yy, 4), FALLING_WATER, "falling column at y={yy}");
        }
        // bottom layer spreads sideways with level 1, then 2, ...
        assert_eq!(w.get_block(5, py + 1, 4), FLOW1);
        assert_eq!(w.get_block(6, py + 1, 4), flow_block(2));
        assert_eq!(w.get_block(4, py + 1, 5), FLOW1);
        // falling column must stay full when its own cell is above water
        assert_eq!(w.get_block(4, py + 2, 4), FALLING_WATER);
    }

    #[test]
    fn save_roundtrip_with_items_furnaces_and_legacy_compat() {
        use crate::items::{FurnaceState, ItemStack, ITEM_DIAMOND, ITEM_IRON_INGOT, ITEM_RAW_IRON, ITEM_STICK};
        use crate::mobs::{MobKind, MobSave};
        use crate::player::{GameMode, Player, PlayerSave};
        let path_buf = std::env::temp_dir().join(format!("mcr_test_{}_mcr3.mcr", std::process::id()));
        let path = path_buf.to_str().unwrap().to_string();

        let mut w = World::new(12345);
        w.ensure_chunk(0, 0);
        w.set_block(3, 100, 3, BRICKS);
        w.set_block(4, 100, 3, GLASS);
        w.time = 333.5;
        w.furnaces.insert((10, 80, 12), FurnaceState {
            input: Some(ItemStack::new(crate::block::IRON_ORE as u16, 3)),
            fuel: Some(ItemStack::new(crate::items::ITEM_COAL, 5)),
            output: Some(ItemStack::new(ITEM_IRON_INGOT, 2)),
            burn_time: 41.5,
            burn_total: 80.0,
            cook_progress: 3.25,
        });
        let mut chest = ChestState::default();
        chest.slots[0] = Some(ItemStack::new(crate::block::OAK_PLANKS as u16, 9));
        chest.slots[26] = Some(ItemStack::new(ITEM_DIAMOND, 1));
        w.chests.insert((-7, 71, 4), chest);
        let mut p = Player::new(Vec3::new(8.5, 75.0, 8.5));
        p.health = 13.0;
        p.mode = GameMode::Creative;
        p.hunger = 11.0;
        p.inv.slots[2] = Some(ItemStack::new(BRICKS as u16, 17));
        p.inv.slots[10] = Some(ItemStack::new(ITEM_STICK, 64));
        p.inv.slots[11] = Some(ItemStack::new(ITEM_DIAMOND, 3));
        p.inv.slots[12] = Some(ItemStack::new(crate::items::tool_item(2, crate::items::ToolKind::Pickaxe), 1));
        p.inv.slots[12].as_mut().unwrap().dur = 77;
        p.selected = 2;
        let ps = PlayerSave::from_player(&p);
        let mobs = vec![
            MobSave { kind: MobKind::Cow, pos: Vec3::new(1.5, 70.0, 2.5), yaw: 1.25, health: 7.0 },
            MobSave { kind: MobKind::Zombie, pos: Vec3::new(-3.0, 66.0, 9.0), yaw: -0.5, health: 14.0 },
        ];
        w.save(&path, &ps, &mobs).expect("save");
        let (w2, ps2, mobs2) = World::load(&path).expect("load");
        assert_eq!(w2.seed, 12345);
        assert_eq!(w2.edits, w.edits, "block edits must survive save/load");
        assert!((w2.time - 333.5).abs() < 1e-9);
        assert!((ps2.pos - ps.pos).length() < 1e-5);
        assert!((ps2.health - 13.0).abs() < 1e-5);
        assert_eq!(ps2.selected, 2);
        assert_eq!(ps2.mode, GameMode::Creative);
        assert!((ps2.hunger - 11.0).abs() < 1e-5);
        assert_eq!(ps2.inv.slots[2].map(|s| (s.id, s.count)), Some((BRICKS as u16, 17)));
        assert_eq!(ps2.inv.slots[10].map(|s| (s.id, s.count)), Some((ITEM_STICK, 64)));
        assert_eq!(ps2.inv.slots[12].map(|s| (s.id, s.count, s.dur)), Some((crate::items::tool_item(2, crate::items::ToolKind::Pickaxe), 1, 77)));
        assert_eq!(mobs2.len(), 2);
        assert_eq!(mobs2[0].kind, MobKind::Cow);
        assert!((mobs2[0].health - 7.0).abs() < 1e-5);
        assert_eq!(mobs2[1].kind, MobKind::Zombie);
        let f = w2.furnaces.get(&(10, 80, 12)).expect("furnace state must survive");
        assert_eq!(f.input.map(|s| (s.id, s.count)), Some((crate::block::IRON_ORE as u16, 3)));
        assert_eq!(f.fuel.map(|s| s.id), Some(crate::items::ITEM_COAL));
        assert_eq!(f.output.map(|s| (s.id, s.count)), Some((ITEM_IRON_INGOT, 2)));
        assert!((f.burn_time - 41.5).abs() < 1e-4 && (f.cook_progress - 3.25).abs() < 1e-4);
        let c = w2.chests.get(&(-7, 71, 4)).expect("chest state must survive");
        assert_eq!(c.slots[0].map(|s| (s.id, s.count)), Some((crate::block::OAK_PLANKS as u16, 9)));
        assert_eq!(c.slots[26].map(|s| (s.id, s.count)), Some((ITEM_DIAMOND, 1)));
        assert!(c.slots[1..26].iter().all(|s| s.is_none()));
        let _ = std::fs::remove_file(&path);

        // helper: old-format player block (MCR1/MCR2 layout: 9-byte hotbar, no inventory)
        let write_legacy_player = |out: &mut Vec<u8>| {
            for v in [1.0f32, 70.0, 2.0, 0.5, -0.2, 20.0, 1.0, 70.0, 2.0] {
                out.extend_from_slice(&v.to_le_bytes());
            }
            out.push(0u8); // flying
            out.extend_from_slice(&[1u8, 2, 3, 4, 5, 6, 7, 8, 9]); // legacy hotbar
            out.push(1u8); // selected
        };

        // old MCR1 files (no mobs/furnaces/inventory) must still load
        let path1_buf = std::env::temp_dir().join(format!("mcr_test_{}_mcr1.mcr", std::process::id()));
        let path1 = path1_buf.to_str().unwrap().to_string();
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(b"MCR1");
        out.extend_from_slice(&777u32.to_le_bytes());
        out.extend_from_slice(&50.0f64.to_le_bytes());
        for v in [1.0f32, 70.0, 2.0] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&1u32.to_le_bytes()); // one edit
        out.extend_from_slice(&0i32.to_le_bytes());
        out.extend_from_slice(&0i32.to_le_bytes());
        let idx = crate::world::chunk_idx(2, 100, 2) as u16;
        out.extend_from_slice(&idx.to_le_bytes());
        out.push(BRICKS);
        write_legacy_player(&mut out);
        std::fs::write(&path1, out).unwrap();
        let (w1, ps1, mobs1) = World::load(&path1).expect("MCR1 must still load");
        assert_eq!(w1.seed, 777);
        assert!(mobs1.is_empty());
        assert!(w1.furnaces.is_empty());
        assert!(ps1.inv.is_empty());
        assert_eq!(ps1.mode, GameMode::Survival);
        assert_eq!(w1.edits.get(&(0, 0)).and_then(|m| m.get(&idx)), Some(&BRICKS));
        let _ = std::fs::remove_file(&path1);

        // old MCR2 files (mobs, legacy player, no furnaces) must still load
        let path2_buf = std::env::temp_dir().join(format!("mcr_test_{}_mcr2.mcr", std::process::id()));
        let path2 = path2_buf.to_str().unwrap().to_string();
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(b"MCR2");
        out.extend_from_slice(&555u32.to_le_bytes());
        out.extend_from_slice(&10.0f64.to_le_bytes());
        for v in [1.0f32, 70.0, 2.0] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&0u32.to_le_bytes());
        write_legacy_player(&mut out);
        out.extend_from_slice(&1u32.to_le_bytes());
        MobSave { kind: MobKind::Sheep, pos: Vec3::new(4.0, 72.0, 5.0), yaw: 0.3, health: 8.0 }.write(&mut out);
        std::fs::write(&path2, out).unwrap();
        let (w2, ps2, mobs2) = World::load(&path2).expect("MCR2 must still load");
        assert_eq!(w2.seed, 555);
        assert_eq!(mobs2.len(), 1);
        assert_eq!(mobs2[0].kind, MobKind::Sheep);
        assert!(ps2.inv.is_empty());
        let _ = std::fs::remove_file(&path2);
        let _ = ITEM_RAW_IRON;
    }

    #[test]
    fn landmarks_get_generated_somewhere() {
        let w = World::new(20261214);
        let mut pyramid = false;
        let mut tower = false;
        for rz in -12..=12 {
            for rx in -12..=12 {
                let hv = hash2(rx, rz, w.seed.wrapping_add(6000));
                let wx = rx * REGION + 24 + (hv % 96) as i32;
                let wz = rz * REGION + 24 + ((hv >> 8) % 96) as i32;
                let col = w.column_info(wx, wz);
                let kind = (hv >> 16) % 4;
                match col.biome {
                    Biome::Desert if kind < 3 => pyramid = true,
                    Biome::Plains | Biome::Savanna | Biome::Forest | Biome::Taiga if kind == 0 => tower = true,
                    _ => {}
                }
                if pyramid && tower { break; }
            }
        }
        assert!(pyramid, "expected at least one desert pyramid region");
        assert!(tower, "expected at least one watchtower region");
    }

    #[test]
    fn villages_generate_with_houses_chests_and_farm() {
        // find a village on any of a few seeds (about one region in four is a candidate)
        let mut found = None;
        'seeds: for seed in [20261214u32, 42, 7, 1, 99, 31337, 555] {
            let w = World::new(seed);
            for rz in -14..=14 {
                for rx in -14..=14 {
                    if let Some((vx, vz, _)) = w.village_site(rx, rz) {
                        found = Some((w, vx, vz));
                        break 'seeds;
                    }
                }
            }
        }
        let (mut w, vx, vz) = found.expect("no village site found in any scanned seed");
        let (ccx, ccz) = (vx >> 4, vz >> 4);
        for dz in -2..=2 {
            for dx in -2..=2 {
                w.ensure_chunk(ccx + dx, ccz + dz);
            }
        }
        let (mut chests, mut farmland, mut water, mut paths, mut tables, mut furnaces) = (0, 0, 0, 0, 0, 0);
        let mut chest_ok = true;
        for dz in -20..=20 {
            for dx in -20..=20 {
                for y in (SEA_LEVEL..WORLD_HEIGHT as i32 - 4).rev() {
                    match w.get_block(vx + dx, y, vz + dz) {
                        CHEST => {
                            chests += 1;
                            // every chest stands on a solid floor with air above it
                            let below = w.get_block(vx + dx, y - 1, vz + dz);
                            let above = w.get_block(vx + dx, y + 1, vz + dz);
                            if !matches!(below, OAK_PLANKS | COBBLE) || !matches!(above, AIR | OAK_PLANKS | BRICKS) {
                                chest_ok = false;
                            }
                            break;
                        }
                        FARMLAND => {
                            farmland += 1;
                            break;
                        }
                        GRAVEL => {
                            paths += 1;
                            break;
                        }
                        CRAFTING_TABLE => {
                            tables += 1;
                        }
                        FURNACE => {
                            furnaces += 1;
                        }
                        _ => {}
                    }
                }
            }
        }
        for dz in -2..=2 {
            for dx in -2..=2 {
                let (x, z) = (vx + dx, vz + dz);
                let gy = w.column_info(x, z).height;
                if w.get_block(x, gy, z) == WATER {
                    water += 1;
                }
            }
        }
        assert!(chests >= 5, "expected 5 house chests, got {chests}");
        assert!(chest_ok, "a chest is not standing in a reachable spot");
        assert!(farmland >= 12, "expected tilled farmland rows, got {farmland}");
        assert!(water >= 1, "well or irrigation water missing");
        assert!(paths >= 60, "expected village roads, got {paths}");
        assert!(tables >= 4, "expected crafting tables in the houses, got {tables}");
        assert!(furnaces >= 2, "expected furnaces in the long houses, got {furnaces}");
    }

    #[test]
    fn dungeons_and_mineshafts_generate() {
        let mut d_found = None;
        let mut m_found = None;
        for seed in [20261214u32, 42, 7, 1, 99, 31337, 555, 1234, 2024, 77] {
            let w = World::new(seed);
            for rz in -12..=12 {
                for rx in -12..=12 {
                    if d_found.is_none() {
                        if let Some((dx, dy, dz)) = w.dungeon_site(rx, rz) {
                            d_found = Some((seed, dx, dy, dz));
                        }
                    }
                    if m_found.is_none() {
                        if let Some((mx, my, mz)) = w.mineshaft_site(rx, rz) {
                            m_found = Some((seed, mx, my, mz));
                        }
                    }
                }
            }
            if d_found.is_some() && m_found.is_some() {
                break;
            }
        }
        // ---- dungeon ----
        let (dseed, dx, dy, dz) = d_found.expect("no dungeon site found");
        let mut w = World::new(dseed);
        for cdz in -1..=1 {
            for cdx in -1..=1 {
                w.ensure_chunk((dx >> 4) + cdx, (dz >> 4) + cdz);
            }
        }
        assert_eq!(w.get_block(dx, dy + 1, dz), SPAWNER, "spawner must sit in the middle of the room");
        assert_eq!(w.get_block(dx - 2, dy + 1, dz - 2), CHEST, "dungeon chest 1");
        assert_eq!(w.get_block(dx + 2, dy + 1, dz + 2), CHEST, "dungeon chest 2");
        assert_eq!(w.get_block(dx + 1, dy + 1, dz + 1), AIR, "room interior must be open");
        assert_eq!(w.get_block(dx, dy + 2, dz + 1), AIR);
        assert!(matches!(w.get_block(dx, dy, dz), COBBLE | MOSSY_COBBLE), "room floor");
        assert!(matches!(w.get_block(dx + 3, dy + 1, dz), COBBLE | MOSSY_COBBLE), "room wall");
        assert!(matches!(w.get_block(dx, dy + 4, dz), COBBLE | MOSSY_COBBLE), "room ceiling");
        assert_ne!(w.get_block(dx, dy + 5, dz), AIR, "dungeon must be buried under ground");
        let mut mossy = 0;
        for yy in 0..=4 {
            for lz in -3..=3 {
                for lx in -3..=3 {
                    if w.get_block(dx + lx, dy + yy, dz + lz) == MOSSY_COBBLE {
                        mossy += 1;
                    }
                }
            }
        }
        assert!(mossy >= 15, "expected a mossy dungeon shell, got {mossy} mossy blocks");

        // ---- mineshaft ----
        let (mseed, mx, my, mz) = m_found.expect("no mineshaft site found");
        let mut w = World::new(mseed);
        for cdz in -2..=2 {
            for cdx in -2..=2 {
                w.ensure_chunk((mx >> 4) + cdx, (mz >> 4) + cdz);
            }
        }
        assert_eq!(w.get_block(mx + 1, my + 1, mz + 1), AIR, "hub must be carved open");
        for step in [6i32, 12, 20] {
            assert_eq!(w.get_block(mx + 1 + step, my, mz + 1), AIR, "+X corridor floor layer at +{step}");
            assert_eq!(w.get_block(mx + 1 + step, my + 1, mz + 1), AIR, "+X corridor middle at +{step}");
            assert_eq!(w.get_block(mx + 1 + step, my + 2, mz + 1), AIR, "+X corridor top at +{step}");
            assert_eq!(w.get_block(mx + 1, my + 1, mz + 1 + step), AIR, "+Z corridor middle at +{step}");
            assert_eq!(w.get_block(mx - 1 - step, my + 1, mz + 1), AIR, "-X corridor middle at -{step}");
        }
        let (mut beams, mut posts, mut chests, mut chest_ok) = (0, 0, 0, true);
        for lz in (mz - 31)..=(mz + 31) {
            for lx in (mx - 31)..=(mx + 31) {
                for ly in my..=(my + 2) {
                    match w.get_block(lx, ly, lz) {
                        OAK_PLANKS if ly == my + 2 => beams += 1,
                        OAK_LOG if ly == my => posts += 1,
                        CHEST if ly == my => {
                            chests += 1;
                            let below = w.get_block(lx, my - 1, lz);
                            if below == AIR || crate::block::is_liquid(below) {
                                chest_ok = false;
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        assert!(beams >= 8, "expected plank crossbeams along the corridors, got {beams}");
        assert!(posts >= 8, "expected log support posts, got {posts}");
        assert!(chests >= 1 && chest_ok, "expected at least one supported chest at a dead end, got {chests}");
    }

    #[test]
    fn caves_have_caverns_and_decorations() {
        let mut found: Option<(u32, i32, i32)> = None;
        for seed in [42u32, 20261214, 7, 1, 99, 555, 1234, 31337] {
            let w = World::new(seed);
            'scan: for cz in -3..=3 {
                for cx in -3..=3 {
                    let mut all_land = true;
                    for lz in [0, 15] {
                        for lx in [0, 15] {
                            let col = w.column_info(cx * 16 + lx, cz * 16 + lz);
                            if matches!(col.biome, Biome::Ocean | Biome::Beach) || col.height < SEA_LEVEL + 6 {
                                all_land = false;
                            }
                        }
                    }
                    if all_land {
                        found = Some((seed, cx, cz));
                        break 'scan;
                    }
                }
            }
            if found.is_some() {
                break;
            }
        }
        let (seed, ccx, ccz) = found.expect("no land chunk region found");
        let w = World::new(seed);
        let (mut stalag, mut stalac, mut glow, mut shroom, mut moss, mut cave_air) = (0, 0, 0, 0, 0, 0);
        for dz in -2..=2 {
            for dx in -2..=2 {
                let (cx, cz) = (ccx + dx, ccz + dz);
                let ch = World::generate_chunk_standalone(seed, cx, cz, None);
                for lz in 0..16usize {
                    for lx in 0..16usize {
                        let col = w.column_info(cx * 16 + lx as i32, cz * 16 + lz as i32);
                        let top = (col.height - 4).max(6) as usize;
                        for y in 5..top.min(WORLD_HEIGHT - 1) {
                            match ch.blocks[chunk_idx(lx, y, lz)] {
                                STALAGMITE => stalag += 1,
                                STALACTITE => stalac += 1,
                                GLOW_MUSHROOM => glow += 1,
                                CAVE_MUSHROOM => shroom += 1,
                                CAVE_MOSS => moss += 1,
                                AIR if col.height as usize > y + 6 => cave_air += 1,
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        assert!(cave_air > 300, "expected underground caves/caverns, got {cave_air} underground air cells");
        let total_decor = stalag + stalac + glow + shroom + moss;
        assert!(
            total_decor > 20,
            "expected cave decorations, got {total_decor} (stalagmites {stalag}, stalactites {stalac}, glow {glow}, moss {moss})"
        );
        assert!(stalag > 0 && stalac > 0, "both floor stalagmites and ceiling stalactites should appear: {stalag}/{stalac}");
        // cave decorations never reach the surface crust
        let ch = World::generate_chunk_standalone(seed, ccx, ccz, None);
        let mut shallow = 0;
        for lz in 0..16usize {
            for lx in 0..16usize {
                let h = w.column_info(ccx * 16 + lx as i32, ccz * 16 + lz as i32).height as usize;
                for y in h.saturating_sub(4)..WORLD_HEIGHT {
                    let b = ch.blocks[chunk_idx(lx, y, lz)];
                    if matches!(b, STALAGMITE | STALACTITE | GLOW_MUSHROOM | CAVE_MUSHROOM | CAVE_MOSS) {
                        shallow += 1;
                    }
                }
            }
        }
        assert_eq!(shallow, 0, "cave decorations must stay underground");
    }

    #[test]
    fn temples_igloos_outposts_and_shipwrecks_generate() {
        let seeds = [42u32, 20261214, 7, 1, 99, 555, 1234, 31337, 2024, 77, 2025];
        let mut temple = None;
        let mut igloo = None;
        let mut outpost = None;
        let mut wreck = None;
        for seed in seeds {
            let w = World::new(seed);
            for rz in -16..=17 {
                for rx in -16..=17 {
                    if temple.is_none() {
                        if let Some((x, z)) = w.temple_site(rx, rz) {
                            temple = Some((seed, x, z));
                        }
                    }
                    if igloo.is_none() {
                        if let Some((x, z)) = w.igloo_site(rx, rz) {
                            igloo = Some((seed, x, z));
                        }
                    }
                    if outpost.is_none() {
                        if let Some((x, z)) = w.outpost_site(rx, rz) {
                            outpost = Some((seed, x, z));
                        }
                    }
                    if wreck.is_none() {
                        if let Some((x, y, z)) = w.shipwreck_site(rx, rz) {
                            wreck = Some((seed, x, y, z));
                        }
                    }
                    if temple.is_some() && igloo.is_some() && outpost.is_some() && wreck.is_some() {
                        break;
                    }
                }
                if temple.is_some() && igloo.is_some() && outpost.is_some() && wreck.is_some() {
                    break;
                }
            }
            if temple.is_some() && igloo.is_some() && outpost.is_some() && wreck.is_some() {
                break;
            }
        }
        let load_around = |seed: u32, x: i32, z: i32| -> World {
            let mut w = World::new(seed);
            for dz in -1..=1 {
                for dx in -1..=1 {
                    w.ensure_chunk((x >> 4) + dx, (z >> 4) + dz);
                }
            }
            w
        };
        // ---- jungle temple ----
        let (seed, tx, tz) = temple.expect("no jungle temple site found");
        let w = load_around(seed, tx, tz);
        let mut y0 = 0;
        for dz in -5..=5 {
            for dx in -5..=5 {
                y0 = y0.max(w.column_info(tx + dx, tz + dz).height);
            }
        }
        assert_eq!(w.get_block(tx, y0 + 1, tz), AIR, "temple treasure room must be open");
        assert_eq!(w.get_block(tx, y0 + 2, tz), AIR);
        assert_eq!(w.get_block(tx - 2, y0 + 1, tz - 2), CHEST, "temple chest 1");
        assert_eq!(w.get_block(tx + 2, y0 + 1, tz + 2), CHEST, "temple chest 2");
        assert_eq!(w.get_block(tx, y0 + 1, tz + 5), AIR, "temple doorway through the +Z wall");
        assert!(matches!(w.get_block(tx, y0 + 3, tz), STONE_BRICKS | MOSSY_COBBLE), "temple room ceiling");
        let (mut bricks, mut mossy) = (0, 0);
        for y in (y0 + 1)..=(y0 + 11) {
            for dz in -5..=5 {
                for dx in -5..=5 {
                    match w.get_block(tx + dx, y, tz + dz) {
                        STONE_BRICKS => bricks += 1,
                        MOSSY_COBBLE => mossy += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(bricks > 120 && mossy > 30, "expected a big mossy brick temple, got {bricks} bricks / {mossy} mossy");
        // ---- igloo ----
        let (seed, ix, iz) = igloo.expect("no igloo site found");
        let w = load_around(seed, ix, iz);
        let mut iy = 0;
        for dz in -2..=2 {
            for dx in -2..=2 {
                iy = iy.max(w.column_info(ix + dx, iz + dz).height);
            }
        }
        assert_eq!(w.get_block(ix, iy + 2, iz), AIR, "igloo interior must be open");
        assert_eq!(w.get_block(ix - 1, iy + 1, iz - 1), CHEST, "igloo chest");
        assert_eq!(w.get_block(ix + 1, iy + 1, iz - 1), FURNACE, "igloo furnace");
        assert_eq!(w.get_block(ix + 1, iy + 1, iz + 1), CRAFTING_TABLE, "igloo crafting table");
        assert_eq!(w.get_block(ix, iy + 1, iz + 2), AIR, "igloo doorway");
        assert_eq!(w.get_block(ix + 2, iy + 1, iz), ICE, "igloo ice window");
        assert_eq!(w.get_block(ix, iy + 4, iz), SNOW, "igloo roof");
        // ---- outpost ----
        let (seed, ox, oz) = outpost.expect("no outpost site found");
        let w = load_around(seed, ox, oz);
        let mut oy = 0;
        for dz in -3..=3 {
            for dx in -3..=3 {
                oy = oy.max(w.column_info(ox + dx, oz + dz).height);
            }
        }
        assert_eq!(w.get_block(ox, oy + 1, oz + 3), AIR, "outpost door at the base");
        assert_eq!(w.get_block(ox, oy + 6, oz), AIR, "outpost shaft interior");
        assert_eq!(w.get_block(ox - 2, oy + 1, oz - 2), OAK_PLANKS, "first spiral step");
        assert_eq!(w.get_block(ox, oy + 13, oz), OAK_PLANKS, "top platform");
        assert_eq!(w.get_block(ox + 2, oy + 14, oz - 2), CHEST, "reward chest on the platform");
        assert!(matches!(w.get_block(ox + 3, oy + 1, oz), COBBLE | MOSSY_COBBLE), "outpost wall");
        let mut logs = 0;
        for y in (oy + 1)..=(oy + 14) {
            if w.get_block(ox - 3, y, oz - 3) == OAK_LOG {
                logs += 1;
            }
        }
        assert!(logs >= 12, "log corner column should run the full tower height, got {logs}");
        // ---- sunken ship ----
        let (seed, sx, sy, sz) = wreck.expect("no shipwreck site found");
        let w = load_around(seed, sx, sz);
        let y0 = sy + 1;
        assert_eq!(w.get_block(sx, y0, sz), OAK_LOG, "mast foot on the keel");
        assert_eq!(w.get_block(sx, y0 + 6, sz), OAK_LOG, "mast top");
        assert_eq!(w.get_block(sx + 1, y0, sz), OAK_PLANKS, "hull floor");
        assert_eq!(w.get_block(sx + 2, y0 + 1, sz), AIR, "dry hold interior (water displaced)");
        assert!(matches!(w.get_block(sx, y0 + 1, sz + 2), OAK_PLANKS | OAK_LOG), "hull side wall");
        assert_eq!(w.get_block(sx - 3, y0 + 1, sz), CHEST, "shipwreck chest aft");
        assert_eq!(w.get_block(sx + 3, y0 + 1, sz), CHEST, "shipwreck chest fore");
        assert_eq!(w.get_block(sx + 4, y0 + 2, sz), AIR, "broken bow opening");
        let seabed = w.get_block(sx, sy, sz);
        assert!(seabed != AIR && !crate::block::is_water(seabed), "solid seabed supports the keel, got {seabed}");
    }

    #[test]
    fn lava_spreads_four_blocks_and_recedes() {
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(4, y, 4, crate::block::LAVA);
        w.enqueue_lava(4, y, 4);
        w.lava_ticks(20);
        assert_eq!(w.get_block(5, y, 4), crate::block::flow_lava(1), "adjacent cell level 1");
        assert_eq!(w.get_block(6, y, 4), crate::block::flow_lava(2));
        assert_eq!(w.get_block(7, y, 4), crate::block::flow_lava(3));
        assert_eq!(w.get_block(8, y, 4), crate::block::flow_lava(4));
        assert_eq!(w.get_block(2, y, 4), crate::block::flow_lava(2));
        assert_eq!(w.get_block(0, y, 4), crate::block::flow_lava(4));
        assert_eq!(w.get_block(9, y, 4), AIR, "lava stops at 4 blocks, unlike water's 7");
        assert_eq!(w.get_block(0, y, 0), AIR, "diagonal out of reach");
        assert_eq!(w.get_block(4, y + 1, 4), AIR, "lava must not climb upward");

        // falls over an opened edge
        w.set_block(5, py, 4, AIR);
        w.notify_fluid(5, py, 4);
        w.lava_ticks(30);
        assert_eq!(w.get_block(5, py, 4), crate::block::LAVA_FALLING, "lava falls off the edge");

        // remove the source: flowing lava drains away
        w.set_block(4, y, 4, AIR);
        w.notify_fluid(4, y, 4);
        w.lava_ticks(400);
        let mut remaining = 0;
        for z in 0..9 {
            for x in 0..9 {
                for yy in py..=py + 10 {
                    if crate::block::is_lava(w.get_block(x, yy, z)) {
                        remaining += 1;
                    }
                }
            }
        }
        assert_eq!(remaining, 0, "unsupported lava flow must recede");
    }

    #[test]
    fn lava_quenches_into_obsidian_and_cobblestone() {
        let (mut w, py) = water_arena();
        let y = py + 1;
        // lava source next to water -> obsidian
        w.set_block(4, y, 4, WATER);
        w.set_block(5, y, 4, crate::block::LAVA);
        w.notify_fluid(5, y, 4);
        w.lava_ticks(3);
        assert_eq!(w.get_block(5, y, 4), OBSIDIAN, "source lava + water = obsidian");
        // flowing lava next to water -> cobblestone
        let (mut w2, py2) = water_arena();
        let y2 = py2 + 1;
        w2.set_block(4, y2, 4, crate::block::LAVA);
        w2.enqueue_lava(4, y2, 4);
        w2.lava_ticks(6);
        assert_eq!(w2.get_block(5, y2, 4), crate::block::flow_lava(1));
        w2.set_block(6, y2, 4, WATER);
        w2.notify_fluid(6, y2, 4);
        w2.lava_ticks(6);
        assert_eq!(w2.get_block(5, y2, 4), COBBLE, "flowing lava + water = cobblestone");
        assert_eq!(w2.get_block(4, y2, 4), crate::block::LAVA, "source survives if only flow touched water");
    }

    #[test]
    fn generated_world_has_deep_lava() {
        let mut found_any = 0;
        for seed in [42u32, 7, 2024] {
            let w = World::new(seed);
            let mut found = 0;
            for cz in 0..3 {
                for cx in 0..3 {
                    let ch = World::generate_chunk_standalone(seed, cx, cz, None);
                    for y in 4..=12usize {
                        for z in 0..CHUNK_SIZE {
                            for x in 0..CHUNK_SIZE {
                                if crate::block::is_lava(ch.blocks[chunk_idx(x, y, z)]) {
                                    found += 1;
                                }
                            }
                        }
                    }
                }
            }
            let _ = w;
            if found > 0 {
                found_any += 1;
            }
        }
        assert!(found_any > 0, "deep caves should hold lava lakes in at least one seed");
    }


    #[test]
    fn logic_gates_and_toggle_follow_truth_tables() {
        // NOT gate: lever at back, lamp at front
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(4, y, 4, REDSTONE_NOT);
        w.set_component_facing(4, y, 4, 0);
        w.set_block(3, y, 4, LEVER);
        w.set_block(5, y, 4, REDSTONE_LAMP_OFF);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_ON, "NOT with unpowered input outputs on");
        w.toggle_lever(3, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_OFF, "NOT with powered input outputs off");
        w.toggle_lever(3, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_ON);

        // AND gate: back input A, side input B
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(4, y, 4, REDSTONE_AND);
        w.set_component_facing(4, y, 4, 0);
        w.set_block(3, y, 4, LEVER); // back
        w.set_block(4, y, 5, LEVER); // side B
        w.set_block(5, y, 4, REDSTONE_LAMP_OFF);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_OFF, "AND 0,0 -> 0");
        w.toggle_lever(3, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_OFF, "AND 1,0 -> 0");
        w.toggle_lever(3, y, 4);
        w.toggle_lever(4, y, 5);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_OFF, "AND 0,1 -> 0");
        w.toggle_lever(3, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_ON, "AND 1,1 -> 1");

        // OR gate
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(4, y, 4, REDSTONE_OR);
        w.set_component_facing(4, y, 4, 0);
        w.set_block(3, y, 4, LEVER);
        w.set_block(4, y, 5, LEVER);
        w.set_block(5, y, 4, REDSTONE_LAMP_OFF);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_OFF, "OR 0,0 -> 0");
        w.toggle_lever(4, y, 5);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_ON, "OR 0,1 -> 1");
        w.toggle_lever(4, y, 5);
        w.toggle_lever(3, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_ON, "OR 1,0 -> 1");
        w.toggle_lever(3, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_OFF, "OR 0,0 -> 0");

        // toggle switch: flips on the rising edge of the back input, stays otherwise
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(4, y, 4, TOGGLE_OFF);
        w.set_component_facing(4, y, 4, 0);
        w.set_block(3, y, 4, LEVER);
        w.set_block(5, y, 4, REDSTONE_LAMP_OFF);
        w.resolve_redstone();
        assert_eq!(w.get_block(4, y, 4), TOGGLE_OFF);
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_OFF);
        w.toggle_lever(3, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(4, y, 4), TOGGLE_ON, "rising edge flips toggle on");
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_ON);
        w.toggle_lever(3, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(4, y, 4), TOGGLE_ON, "falling edge keeps toggle latched");
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_ON);
        w.toggle_lever(3, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(4, y, 4), TOGGLE_OFF, "second rising edge flips toggle off");
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_OFF);
    }

    #[test]
    fn spike_trap_arms_and_proximity_sensor_switches() {
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(4, y, 4, LEVER);
        w.set_block(5, y, 4, SPIKE_TRAP);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), SPIKE_TRAP, "unpowered trap stays retracted");
        w.toggle_lever(4, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), SPIKE_TRAP_ARMED, "powered trap arms");
        w.toggle_lever(4, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), SPIKE_TRAP, "trap retracts when power drops");

        // proximity sensor emits power while active
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(4, y, 4, PROX_SENSOR);
        w.set_block(5, y, 4, REDSTONE_LAMP_OFF);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_OFF);
        assert!(w.set_sensor(4, y, 4, true));
        assert_eq!(w.get_block(4, y, 4), PROX_SENSOR_ON);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_ON, "active sensor powers the lamp");
        assert!(w.set_sensor(4, y, 4, false));
        assert_eq!(w.get_block(4, y, 4), PROX_SENSOR);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_OFF);
        assert!(!w.set_sensor(4, y, 4, false), "no change when already idle");
        assert!(!w.set_sensor(3, y, 4, true), "rejects a non-sensor block");
    }

    #[test]
    fn gate_and_toggle_state_save_roundtrip() {
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(4, y, 4, REDSTONE_AND);
        w.set_component_facing(4, y, 4, 2);
        w.set_block(6, y, 4, TOGGLE_OFF);
        w.set_component_facing(6, y, 4, 1);
        // latch the toggle once so both the output and the stored edge flag are non-default
        w.set_block(7, y, 4, LEVER);
        w.toggle_lever(7, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(6, y, 4), TOGGLE_ON);
        let gates = w.gates.clone();
        let toggles = w.toggles.clone();
        assert_eq!(gates.get(&(4, y, 4)).copied(), Some(2));
        assert_eq!(toggles.get(&(6, y, 4)).copied(), Some((1, true, true)));
        let pl = crate::player::Player::new(w.spawn);
        let data = w.encode_save(&crate::player::PlayerSave::from_player(&pl), &[]);
        let path = std::env::temp_dir().join(format!("mcr_rs2_save_{}.bin", std::process::id()));
        std::fs::write(&path, &data).unwrap();
        let (loaded, _, _, _) = World::load_full(path.to_str().unwrap()).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded.gates.get(&(4, y, 4)).copied(), Some(2));
        assert_eq!(loaded.toggles.get(&(6, y, 4)).copied(), Some((1, true, true)));
    }

    #[test]
    fn redstone_dust_powers_lamp_and_door() {
        let (mut w, py) = water_arena();
        let y = py + 1;
        // lever - dust line (x 2..6) - lamp at x 7; door adjacent to dust at (4, y, 5)
        w.set_block(1, y, 4, LEVER);
        for x in 2..=6 {
            w.set_block(x, y, 4, REDSTONE_WIRE);
        }
        w.set_block(7, y, 4, REDSTONE_LAMP_OFF);
        w.set_block(4, y, 5, DOOR_CLOSED);
        w.resolve_redstone();
        assert_eq!(w.get_block(7, y, 4), REDSTONE_LAMP_OFF, "unpowered lamp stays off");
        assert_eq!(w.get_block(4, y, 5), DOOR_CLOSED, "unpowered door stays closed");
        assert_eq!(w.dust_power_at(2, y, 4), 0);

        // switch the lever on
        assert!(w.toggle_lever(1, y, 4));
        w.resolve_redstone();
        assert_eq!(w.dust_power_at(2, y, 4), 15, "dust next to the lever gets full power");
        assert_eq!(w.dust_power_at(3, y, 4), 14);
        assert_eq!(w.dust_power_at(6, y, 4), 11);
        assert_eq!(w.get_block(7, y, 4), REDSTONE_LAMP_ON, "powered lamp lights up");
        assert_eq!(w.get_block(4, y, 5), DOOR_OPEN, "powered door opens");

        // switch it off again
        assert!(w.toggle_lever(1, y, 4));
        w.resolve_redstone();
        assert_eq!(w.dust_power_at(2, y, 4), 0);
        assert_eq!(w.get_block(7, y, 4), REDSTONE_LAMP_OFF);
        assert_eq!(w.get_block(4, y, 5), DOOR_CLOSED);

        // power a segment with a redstone torch, break the line -> far side loses power
        w.set_block(1, y, 4, REDSTONE_TORCH);
        w.resolve_redstone();
        assert_eq!(w.dust_power_at(2, y, 4), 15, "redstone torch is a 15 source");
        assert_eq!(w.get_block(7, y, 4), REDSTONE_LAMP_ON);
        w.set_block(4, y, 4, AIR);
        w.resolve_redstone();
        assert_eq!(w.dust_power_at(3, y, 4), 14, "left segment still powered");
        assert_eq!(w.dust_power_at(5, y, 4), 0, "right segment is cut off");
        assert_eq!(w.get_block(7, y, 4), REDSTONE_LAMP_OFF);
        assert_eq!(w.get_block(4, y, 5), DOOR_CLOSED, "door next to broken dust closes");

        // direct lever -> lamp with no dust in between
        let (mut w2, py2) = water_arena();
        let y2 = py2 + 1;
        w2.set_block(1, y2, 4, LEVER);
        w2.set_block(2, y2, 4, REDSTONE_LAMP_OFF);
        w2.toggle_lever(1, y2, 4);
        w2.resolve_redstone();
        assert_eq!(w2.get_block(2, y2, 4), REDSTONE_LAMP_ON);
        // breaking a lever clears its state and turns the lamp off
        w2.set_block(1, y2, 4, AIR);
        w2.resolve_redstone();
        assert!(!w2.levers_on.contains(&(1, y2, 4)));
        assert_eq!(w2.get_block(2, y2, 4), REDSTONE_LAMP_OFF);
    }

    #[test]
    fn redstone_lever_state_survives_mcr5_save() {
        use crate::player::{Player, PlayerSave};
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(1, y, 4, LEVER);
        for x in 2..=4 {
            w.set_block(x, y, 4, REDSTONE_WIRE);
        }
        w.set_block(5, y, 4, REDSTONE_LAMP_OFF);
        w.toggle_lever(1, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_ON);
        let p = Player::new(Vec3::new(4.5, py as f32 + 3.0, 4.5));
        let ps = PlayerSave::from_player(&p);
        let path_buf = std::env::temp_dir().join(format!("mcr_test_{}_mcr5.mcr", std::process::id()));
        let path = path_buf.to_str().unwrap().to_string();
        w.save(&path, &ps, &[]).expect("save MCR5");
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..4], b"MCRB", "save uses MCR11 magic (MCRB)");
        let (mut w2, _ps2, _mobs) = World::load(&path).expect("load MCR5");
        assert!(w2.levers_on.contains(&(1, y, 4)), "lever state restored");
        assert!(!w2.redstone_cells.is_empty(), "redstone cells rebuilt from edits");
        // chunks are generated lazily; once the arena chunk exists redstone resolves again
        w2.ensure_chunk(0, 0);
        w2.resolve_redstone();
        assert_eq!(w2.get_block(5, y, 4), REDSTONE_LAMP_ON, "lamp re-lights after load");
        assert_eq!(w2.dust_power_at(2, y, 4), 15);
        let _ = std::fs::remove_file(&path);
    }


    #[test]
    fn nether_chunks_have_netherrack_lava_quartz_and_glowstone() {
        let mut w = World::new_with_dimension(42, Dimension::Nether);
        assert!(w.daylight() < 0.3, "nether is always dim");
        for cz in 0..3 {
            for cx in 0..3 {
                w.ensure_chunk(cx, cz);
            }
        }
        let mut netherrack = 0;
        let mut lava = 0;
        let mut quartz = 0;
        let mut glow = 0;
        let mut soul = 0;
        for (&(cx, cz), ch) in &w.chunks {
            for lx in 0..CHUNK_SIZE {
                for lz in 0..CHUNK_SIZE {
                    assert_eq!(ch.blocks[chunk_idx(lx, 0, lz)], BEDROCK, "bedrock floor");
                    assert_eq!(ch.blocks[chunk_idx(lx, 127, lz)], BEDROCK, "bedrock ceiling");
                    let _ = (cx, cz);
                }
            }
            for y in 0..WORLD_HEIGHT {
                for lx in 0..CHUNK_SIZE {
                    for lz in 0..CHUNK_SIZE {
                        let b = ch.blocks[chunk_idx(lx, y, lz)];
                        assert!((b as usize) < BLOCK_COUNT, "unknown nether block id {}", b);
                        match b {
                            NETHERRACK => netherrack += 1,
                            LAVA => {
                                lava += 1;
                                assert!(y <= 32, "lava sea only below y 32, found at {}", y);
                            }
                            NETHER_QUARTZ_ORE => quartz += 1,
                            GLOWSTONE => glow += 1,
                            SOUL_SAND => soul += 1,
                            _ => {}
                        }
                    }
                }
            }
        }
        assert!(netherrack > 2000, "netherrack body, got {}", netherrack);
        assert!(lava > 0, "lava sea expected below y 32");
        assert!(quartz > 0, "quartz veins expected");
        assert!(glow > 0, "glowstone clusters expected");
        assert!(soul > 0, "soul sand patches expected");
        // no overworld growth or water in the nether
        for ch in w.chunks.values() {
            assert!(!ch.blocks.iter().any(|&b| is_water(b) || is_plant(b)), "no water/plants in the nether");
        }
    }

    #[test]
    fn nether_fortress_is_deterministic() {
        let mut found = false;
        for seed in [42u32, 7, 99, 123, 2024, 555, 31337, 1, 5, 13] {
            let s = seed;
            for rz in -2..=2 {
                for rx in -2..=2 {
                    let hv = hash2(rx, rz, s.wrapping_add(9200));
                    if hv % 3 != 1 {
                        continue;
                    }
                    let wx = rx * REGION + 40 + (hv % 70) as i32;
                    let wz = rz * REGION + 40 + ((hv >> 8) % 70) as i32;
                    let fy = 48 + ((hv >> 16) % 10) as i32;
                    let mut w = World::new_with_dimension(s, Dimension::Nether);
                    let (cx, cz) = (wx >> 4, wz >> 4);
                    for dz in -2..=2 {
                        for dx in -2..=2 {
                            w.ensure_chunk(cx + dx, cz + dz);
                        }
                    }
                    assert_eq!(w.get_block(wx, fy, wz), NETHER_BRICK, "fortress platform at the center");
                    assert_eq!(w.get_block(wx + 5, fy + 5, wz + 5), GLOWSTONE, "pillar lamp");
                    assert_eq!(w.get_block(wx + 12, fy, wz + 1), NETHER_BRICK, "bridge floor");
                    // determinism: a second world generates the same fortress blocks
                    let mut w2 = World::new_with_dimension(s, Dimension::Nether);
                    w2.ensure_chunk(cx, cz);
                    assert_eq!(w2.get_block(wx, fy, wz), NETHER_BRICK);
                    found = true;
                    break;
                }
                if found {
                    break;
                }
            }
            if found {
                break;
            }
        }
        assert!(found, "expected at least one fortress across scanned seeds");
    }

    fn obsidian_arena() -> (World, i32) {
        let (mut w, py) = water_arena();
        (w, py) // reuse: chunks -1..1 loaded, 9x9 stone platform at py, air above
    }

    fn build_frame(w: &mut World, x0: i32, y0: i32, z: i32, axis_x: bool) {
        let at = |widx: i32, h: i32| -> (i32, i32, i32) {
            if axis_x {
                (x0 + widx, y0 + h, z)
            } else {
                (x0, y0 + h, z + widx)
            }
        };
        for widx in 0..4 {
            let (a, b) = (at(widx, 0), at(widx, 4));
            w.set_block(a.0, a.1, a.2, OBSIDIAN);
            w.set_block(b.0, b.1, b.2, OBSIDIAN);
        }
        for h in 1..=3 {
            let (a, b) = (at(0, h), at(3, h));
            w.set_block(a.0, a.1, a.2, OBSIDIAN);
            w.set_block(b.0, b.1, b.2, OBSIDIAN);
            for widx in 1..=2 {
                let c = at(widx, h);
                w.set_block(c.0, c.1, c.2, AIR);
            }
        }
    }

    #[test]
    fn portals_ignite_clear_and_validate_frames() {
        let (mut w, py) = obsidian_arena();
        let y0 = py + 1;
        // incomplete frame: no top row -> ignition fails
        for x in 2..=5 {
            w.set_block(x, y0, 4, OBSIDIAN);
        }
        assert!(!w.try_ignite_portal(2, y0, 4));
        // complete frame along X
        build_frame(&mut w, 2, y0, 4, true);
        // occupied interior blocks ignition until cleared
        w.set_block(3, y0 + 1, 4, DIRT);
        assert!(!w.try_ignite_portal(2, y0, 4));
        w.set_block(3, y0 + 1, 4, AIR);
        assert!(w.try_ignite_portal(2, y0, 4), "valid frame must ignite");
        for h in 1..=3 {
            for x in 3..=4 {
                assert_eq!(w.get_block(x, y0 + h, 4), NETHER_PORTAL, "portal field at ({x},{h})");
            }
        }
        // breaking a frame block clears the connected portal field
        w.set_block(2, y0 + 1, 4, AIR);
        w.clear_portal_near(2, y0 + 1, 4);
        for h in 1..=3 {
            for x in 3..=4 {
                assert_eq!(w.get_block(x, y0 + h, 4), AIR, "portal cleared");
            }
        }
        // frame along Z (plane spans Z, constant X): use the other side of the platform
        build_frame(&mut w, 1, y0, 2, false);
        assert!(w.try_ignite_portal(1, y0, 2), "frame along Z must also ignite");
        assert_eq!(w.get_block(1, y0 + 1, 3), NETHER_PORTAL);
        assert_eq!(w.get_block(1, y0 + 3, 4), NETHER_PORTAL);
    }

    #[test]
    fn portal_creation_links_dimensions_and_mcr6_roundtrips() {
        use crate::player::{Player, PlayerSave};
        // nether: find_or_create builds a frame in an air pocket, second call reuses it
        let mut nether = World::new_with_dimension(42, Dimension::Nether);
        let arrival = nether.find_or_create_portal(2, 3);
        assert_eq!(nether.dimension, Dimension::Nether);
        assert!(matches!(nether.get_block(arrival.x.floor() as i32, arrival.y.floor() as i32, arrival.z.floor() as i32), NETHER_PORTAL | NETHER_PORTAL));
        let portal_count = |w: &World| -> usize {
            let mut n = 0;
            for x in -8..=12 {
                for z in -8..=12 {
                    for y in 20..100 {
                        if w.get_block(x, y, z) == NETHER_PORTAL {
                            n += 1;
                        }
                    }
                }
            }
            n
        };
        let first = portal_count(&nether);
        assert_eq!(first, 6, "a created portal has a 2x3 field");
        let arrival2 = nether.find_or_create_portal(2, 3);
        assert!((arrival2 - arrival).length() < 8.0, "existing portal must be reused");
        assert_eq!(portal_count(&nether), 6, "no duplicate portal built");
        // block edits from portal creation are recorded (so MCR6 saves them)
        assert!(!nether.edits.is_empty());

        // overworld -> MCR6 save with nether as the other world, then load_full
        let (mut ow, py) = obsidian_arena();
        let y0 = py + 1;
        build_frame(&mut ow, 2, y0, 4, true);
        assert!(ow.try_ignite_portal(2, y0, 4));
        let p = Player::new(Vec3::new(3.5, y0 as f32 + 1.0, 4.5));
        let ps = PlayerSave::from_player(&p);
        let path_buf = std::env::temp_dir().join(format!("mcr_test_{}_mcr6.mcr", std::process::id()));
        let path = path_buf.to_str().unwrap().to_string();
        ow.save_with_nether(&path, &ps, &[], Some(&nether)).expect("save MCR6");
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..4], b"MCRB");
        assert_eq!(bytes[4], 0, "active dimension overworld");
        let (mut w, _p, _m, other) = World::load_full(&path).expect("load MCR6");
        assert_eq!(w.dimension, Dimension::Overworld);
        w.ensure_chunk(0, 0);
        assert_eq!(w.get_block(3, y0 + 1, 4), NETHER_PORTAL, "overworld portal persisted");
        let other = other.expect("nether world saved");
        assert_eq!(other.dimension, Dimension::Nether);
        assert_eq!(other.edits, nether.edits, "nether edits survive MCR6");
        // save with the nether active: dimension flag flips and roles swap on load
        nether.spawn = arrival;
        nether.save_with_nether(&path, &ps, &[], Some(&w)).expect("save active nether");
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes[4], 1, "active dimension nether");
        let (w3, _p3, _m3, other3) = World::load_full(&path).expect("load MCR6 active nether");
        assert_eq!(w3.dimension, Dimension::Nether);
        assert_eq!(other3.map(|o| o.dimension), Some(Dimension::Overworld));
        let _ = std::fs::remove_file(&path);
    }


    #[test]
    fn pistons_push_pull_and_respect_limits() {
        // normal piston pushes a 3-block chain and leaves it shifted when retracting
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(2, y, 4, PISTON);
        w.set_component_facing(2, y, 4, 0); // +X
        for x in 3..=5 {
            w.set_block(x, y, 4, STONE);
        }
        w.set_block(1, y, 4, LEVER);
        w.toggle_lever(1, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(3, y, 4), PISTON_HEAD, "piston head extends into the first cell");
        assert_eq!(w.get_block(4, y, 4), STONE);
        assert_eq!(w.get_block(5, y, 4), STONE);
        assert_eq!(w.get_block(6, y, 4), STONE, "chain shifted by one");
        assert!(w.pistons.get(&(2, y, 4)).map(|s| s.extended).unwrap_or(false));
        w.toggle_lever(1, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(3, y, 4), AIR, "head retracts");
        assert_eq!(w.get_block(4, y, 4), STONE, "normal piston leaves the pushed block");
        assert!(!w.pistons.get(&(2, y, 4)).map(|s| s.extended).unwrap_or(true));

        // sticky piston pulls the block back
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(2, y, 4, STICKY_PISTON);
        w.set_component_facing(2, y, 4, 0);
        w.set_block(3, y, 4, STONE);
        w.set_block(1, y, 4, LEVER);
        w.toggle_lever(1, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(3, y, 4), PISTON_HEAD);
        assert_eq!(w.get_block(4, y, 4), STONE);
        w.toggle_lever(1, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(3, y, 4), STONE, "sticky piston pulls the block back");
        assert_eq!(w.get_block(4, y, 4), AIR);

        // push limit: 13 blocks are too many, 12 are fine
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(2, y, 4, PISTON);
        w.set_component_facing(2, y, 4, 0);
        for x in 3..=15 {
            w.set_block(x, y, 4, STONE);
        }
        w.set_block(1, y, 4, LEVER);
        w.toggle_lever(1, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(3, y, 4), STONE, "13-block chain must not move");
        assert!(!w.pistons.get(&(2, y, 4)).map(|s| s.extended).unwrap_or(true));
        w.set_block(15, y, 4, AIR);
        w.resolve_redstone();
        assert_eq!(w.get_block(3, y, 4), PISTON_HEAD, "12-block chain pushes");
        assert_eq!(w.get_block(15, y, 4), STONE);

        // obsidian and redstone dust block the piston
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(2, y, 4, PISTON);
        w.set_component_facing(2, y, 4, 0);
        w.set_block(3, y, 4, OBSIDIAN);
        w.set_block(1, y, 4, LEVER);
        w.toggle_lever(1, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(3, y, 4), OBSIDIAN, "obsidian is immovable");
        w.set_block(3, y, 4, REDSTONE_WIRE);
        w.resolve_redstone();
        assert_eq!(w.get_block(3, y, 4), REDSTONE_WIRE, "redstone components are not pushed");

        // breaking a piston removes its head; breaking the head clears the base flag
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(2, y, 4, PISTON);
        w.set_component_facing(2, y, 4, 0);
        w.set_block(1, y, 4, LEVER);
        w.toggle_lever(1, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(3, y, 4), PISTON_HEAD);
        w.detach_piston_at(2, y, 4);
        w.set_block(2, y, 4, AIR);
        assert_eq!(w.get_block(3, y, 4), AIR, "head disappears with its piston");

        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(2, y, 4, PISTON);
        w.set_component_facing(2, y, 4, 0);
        w.set_block(1, y, 4, LEVER);
        w.toggle_lever(1, y, 4);
        w.resolve_redstone();
        w.detach_piston_at(3, y, 4);
        w.set_block(3, y, 4, AIR);
        assert!(!w.pistons.get(&(2, y, 4)).map(|s| s.extended).unwrap_or(true), "base flag cleared when the head breaks");
    }

    #[test]
    fn pressure_plate_powers_when_occupied() {
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(4, y, 4, PRESSURE_PLATE_OFF);
        w.set_block(5, y, 4, REDSTONE_WIRE);
        w.set_block(6, y, 4, REDSTONE_LAMP_OFF);
        w.update_pressure_plates(&[]);
        w.resolve_redstone();
        assert_eq!(w.get_block(4, y, 4), PRESSURE_PLATE_OFF);
        assert_eq!(w.get_block(6, y, 4), REDSTONE_LAMP_OFF);
        assert_eq!(w.dust_power_at(5, y, 4), 0);

        w.update_pressure_plates(&[(4, y, 4)]);
        w.resolve_redstone();
        assert_eq!(w.get_block(4, y, 4), PRESSURE_PLATE_ON, "plate clicks on under a foot");
        assert_eq!(w.dust_power_at(5, y, 4), 15);
        assert_eq!(w.get_block(6, y, 4), REDSTONE_LAMP_ON);

        w.update_pressure_plates(&[(0, y, 0)]);
        w.resolve_redstone();
        assert_eq!(w.get_block(4, y, 4), PRESSURE_PLATE_OFF);
        assert_eq!(w.get_block(6, y, 4), REDSTONE_LAMP_OFF);
    }

    #[test]
    fn repeater_delays_rising_and_falling_edges_and_forwards_only() {
        let (mut w, py) = water_arena();
        let y = py + 1;
        // lever at (3) directly behind the repeater at (4) facing +X; lamp in front at (5),
        // side lamp at (4, y, 5) must stay unpowered
        w.set_block(3, y, 4, LEVER);
        w.set_block(4, y, 4, REPEATER_OFF);
        w.set_component_facing(4, y, 4, 0);
        assert_eq!(w.repeaters.get(&(4, y, 4)).unwrap().delay, 2, "default delay is 2 ticks (0.4 s)");
        w.set_block(5, y, 4, REDSTONE_LAMP_OFF);
        w.set_block(4, y, 5, REDSTONE_LAMP_OFF);
        // delay cycle 2 -> 3 -> 4 -> 1 -> 2
        assert!(w.cycle_repeater(4, y, 4));
        assert_eq!(w.repeaters.get(&(4, y, 4)).unwrap().delay, 3);
        w.cycle_repeater(4, y, 4);
        assert_eq!(w.repeaters.get(&(4, y, 4)).unwrap().delay, 4);
        w.cycle_repeater(4, y, 4);
        assert_eq!(w.repeaters.get(&(4, y, 4)).unwrap().delay, 1);
        w.cycle_repeater(4, y, 4);
        assert_eq!(w.repeaters.get(&(4, y, 4)).unwrap().delay, 2);

        w.toggle_lever(3, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_OFF, "repeater delays the rising edge");
        assert_eq!(w.repeaters.get(&(4, y, 4)).unwrap().pending, Some(true));
        assert!(!w.tick_redstone(0.3), "not yet");
        w.resolve_redstone_if_dirty();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_OFF);
        assert!(w.tick_redstone(0.15), "0.45 s > 0.4 s delay -> output flips");
        w.resolve_redstone_if_dirty();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_ON, "front lamp lights");
        assert_eq!(w.get_block(4, y, 5), REDSTONE_LAMP_OFF, "repeater does not power its sides");
        assert_eq!(w.get_block(4, y, 4), REPEATER_ON, "lit repeater texture swaps");

        w.toggle_lever(3, y, 4);
        w.resolve_redstone();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_ON, "falling edge is delayed too");
        assert!(!w.tick_redstone(0.3));
        assert!(w.tick_redstone(0.15));
        w.resolve_redstone_if_dirty();
        assert_eq!(w.get_block(5, y, 4), REDSTONE_LAMP_OFF);
        assert_eq!(w.get_block(4, y, 4), REPEATER_OFF);
    }

    #[test]
    fn mcr7_persists_piston_and_repeater_state() {
        use crate::player::{Player, PlayerSave};
        let (mut w, py) = water_arena();
        let y = py + 1;
        // extended piston pushing a block
        w.set_block(2, y, 4, PISTON);
        w.set_component_facing(2, y, 4, 0);
        w.set_block(3, y, 4, STONE);
        w.set_block(1, y, 4, LEVER);
        w.toggle_lever(1, y, 4);
        // repeater with delay 3 and output on, powering a lamp
        w.set_block(4, y, 6, LEVER);
        w.toggle_lever(4, y, 6);
        w.set_block(5, y, 6, REPEATER_OFF);
        w.set_component_facing(5, y, 6, 0);
        w.cycle_repeater(5, y, 6); // delay 3
        w.set_block(6, y, 6, REDSTONE_LAMP_OFF);
        w.resolve_redstone();
        w.tick_redstone(1.0);
        w.resolve_redstone();
        assert_eq!(w.get_block(6, y, 6), REDSTONE_LAMP_ON);
        assert_eq!(w.get_block(3, y, 4), PISTON_HEAD);

        let p = Player::new(Vec3::new(4.5, py as f32 + 3.0, 4.5));
        let ps = PlayerSave::from_player(&p);
        let path_buf = std::env::temp_dir().join(format!("mcr_test_{}_mcr7.mcr", std::process::id()));
        let path = path_buf.to_str().unwrap().to_string();
        w.save_with_nether(&path, &ps, &[], None).expect("save MCR7");
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..4], b"MCRB");
        let (mut w2, _p2, _m2, _other) = World::load_full(&path).expect("load MCR7");
        w2.ensure_chunk(0, 0);
        let pist = w2.pistons.get(&(2, y, 4)).copied().expect("piston state restored");
        assert_eq!((pist.dir, pist.extended), (0, true));
        assert_eq!(w2.get_block(3, y, 4), PISTON_HEAD, "extended head restored from edits");
        let rep = w2.repeaters.get(&(5, y, 6)).copied().expect("repeater state restored");
        assert_eq!((rep.facing, rep.delay, rep.output), (0, 3, true));
        assert_eq!(w2.get_block(5, y, 6), REPEATER_ON);
        w2.resolve_redstone();
        assert_eq!(w2.get_block(6, y, 6), REDSTONE_LAMP_ON, "repeater still powers the lamp");
        let _ = std::fs::remove_file(&path);
    }


    #[test]
    fn fire_ignites_spreads_burns_out_and_is_extinguished_by_water() {
        let (mut w, py) = water_arena();
        let y = py + 1;
        // needs support
        assert!(!w.ignite_at(4, y + 4, 4, (4, y + 5, 4)), "no solid support -> no fire");
        assert!(w.ignite_at(4, y, 4, (4, py, 4)), "solid ground supports fire");
        assert_eq!(w.get_block(4, y, 4), FIRE);
        assert!(w.fire_cells.contains(&(4, y, 4)));
        // fire does not ignite inside a solid block
        assert!(!w.ignite_at(4, py, 4, (4, py, 4)));

        // spread into a flammable neighbour (planks): try a few ignition spots so the
        // deterministic spread roll is guaranteed to connect in this test
        let mut spread = false;
        for (cx, cz) in [(4, 4), (5, 4), (4, 5), (3, 3), (6, 6), (2, 6), (6, 2), (7, 4), (4, 7)] {
            let (mut w2, py2) = water_arena();
            let y2 = py2 + 1;
            w2.set_block(cx, py2, cz, STONE);
            for dx in -1..=1 {
                for dz in -1..=1 {
                    if dx == 0 && dz == 0 {
                        continue;
                    }
                    w2.set_block(cx + dx, y2, cz + dz, OAK_PLANKS);
                }
            }
            if !w2.ignite_at(cx, y2, cz, (cx, py2, cz)) {
                continue;
            }
            for _ in 0..20 {
                let ignited = w2.tick_fire(0.8);
                if !ignited.is_empty() || w2.fire_cells.len() > 1 {
                    spread = true;
                    break;
                }
            }
            if spread {
                // the burned planks turned into fire (consumed)
                assert!(w2.fire_cells.len() <= 10);
                break;
            }
        }
        assert!(spread, "fire must spread to a flammable block");

        // fire on bare stone burns out on its own
        let (mut w3, py3) = water_arena();
        let y3 = py3 + 1;
        assert!(w3.ignite_at(4, y3, 4, (4, py3, 4)));
        for _ in 0..12 {
            w3.tick_fire(0.8);
        }
        assert_eq!(w3.get_block(4, y3, 4), AIR, "fire must burn out after its life time");
        assert!(w3.fire_cells.is_empty());

        // water next to fire extinguishes it
        let (mut w4, py4) = water_arena();
        let y4 = py4 + 1;
        assert!(w4.ignite_at(4, y4, 4, (4, py4, 4)));
        w4.set_block(5, y4, 4, WATER);
        w4.tick_fire(0.8);
        assert_eq!(w4.get_block(4, y4, 4), AIR, "water must extinguish adjacent fire");
    }

    #[test]
    fn liquid_raycast_finds_sources_and_ignores_solids() {
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(4, y, 4, WATER);
        w.set_block(6, y, 4, STONE);
        let origin = Vec3::new(0.5, y as f32 + 0.5, 4.5);
        let dir = Vec3::new(1.0, 0.0, 0.0);
        let lh = w.raycast_liquid(origin, dir, 8.0).expect("liquid hit");
        assert_eq!(lh.id, WATER);
        assert_eq!(lh.block.x, 4, "raycast_liquid stops at the water cell");
        let solid_hit = w.raycast(origin, dir, 8.0).expect("solid hit");
        assert_eq!(solid_hit.id, STONE, "normal raycast passes through water to the stone");
        assert_eq!(solid_hit.block.x, 6);
        // nothing solid in the way -> nothing hit by either ray
        w.set_block(6, y, 4, AIR);
        assert!(w.raycast_liquid(origin, dir, 8.0).is_some(), "still hits the water");
        // lava source too
        w.set_block(4, y, 4, LAVA);
        assert_eq!(w.raycast_liquid(origin, dir, 8.0).map(|h| h.id), Some(LAVA));
        // a stone in front blocks the liquid ray
        w.set_block(2, y, 4, STONE);
        assert!(w.raycast_liquid(origin, dir, 8.0).is_none());
    }

    #[test]
    fn fire_cells_survive_save_load() {
        use crate::player::{Player, PlayerSave};
        let (mut w, py) = water_arena();
        let y = py + 1;
        assert!(w.ignite_at(4, y, 4, (4, py, 4)));
        let p = Player::new(Vec3::new(2.5, py as f32 + 3.0, 4.5));
        let ps = PlayerSave::from_player(&p);
        let path_buf = std::env::temp_dir().join(format!("mcr_test_{}_fire.mcr", std::process::id()));
        let path = path_buf.to_str().unwrap().to_string();
        w.save_with_nether(&path, &ps, &[], None).expect("save");
        let (mut w2, _p, _m, _o) = World::load_full(&path).expect("load");
        assert!(w2.fire_cells.contains(&(4, y, 4)), "fire cells rebuilt from edits on load");
        w2.ensure_chunk(0, 0);
        assert_eq!(w2.get_block(4, y, 4), FIRE, "fire block restored");
        let _ = std::fs::remove_file(&path);
    }


    #[test]
    fn mcr8_persists_reputation_and_trade_states() {
        use crate::player::{Player, PlayerSave};
        let (mut w, py) = water_arena();
        w.add_reputation((1, -2), 6);
        w.add_reputation((1, -2), 100); // clamped at REP_CAP
        assert_eq!(w.reputation_of((1, -2)), crate::villagers::REP_CAP);
        w.add_reputation((3, 4), -100);
        assert_eq!(w.reputation_of((3, 4)), -crate::villagers::REP_CAP);
        w.set_trade_state((1, -2), 0, 1, 3, 2);
        w.set_trade_state((1, -2), 4, 2, 7, 4);
        w.set_trade_state((9, 9), 0, 0, 0, 0); // zero state is not stored
        assert!(w.trade_states.get(&(9, 9, 0, 0)).is_none());
        let p = Player::new(Vec3::new(4.5, py as f32 + 3.0, 4.5));
        let ps = PlayerSave::from_player(&p);
        let path_buf = std::env::temp_dir().join(format!("mcr_test_{}_mcr9.mcr", std::process::id()));
        let path = path_buf.to_str().unwrap().to_string();
        w.save_with_nether(&path, &ps, &[], None).expect("save MCR8");
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..4], b"MCRB");
        let (mut w2, _p, _m, _o) = World::load_full(&path).expect("load MCR8");
        assert_eq!(w2.reputation_of((1, -2)), crate::villagers::REP_CAP);
        assert_eq!(w2.reputation_of((3, 4)), -crate::villagers::REP_CAP);
        assert_eq!(w2.trade_state((1, -2), 0, 1), (3, 2));
        assert_eq!(w2.trade_state((1, -2), 4, 2), (7, 4));
        assert_eq!(w2.trade_state((5, 5), 0, 0), (0, 0), "missing entries default to unused");
        // clear_trade_state_for wipes only the chosen villager's offers
        w2.clear_trade_state_for((1, -2), 0);
        assert_eq!(w2.trade_state((1, -2), 0, 1), (0, 0));
        assert_eq!(w2.trade_state((1, -2), 4, 2), (7, 4));
        let _ = std::fs::remove_file(&path);
    }


    #[test]
    fn observer_pulses_on_block_change_and_powers_only_its_back() {
        let (mut w, py) = water_arena();
        let y = py + 1;
        // observer at (4) facing +X: detects (5), outputs into (3) behind it
        w.set_block(4, y, 4, OBSERVER);
        w.set_component_facing(4, y, 4, 0);
        assert_eq!(w.observers.get(&(4, y, 4)).map(|s| s.dir), Some(0));
        w.set_block(3, y, 4, REDSTONE_WIRE);
        w.set_block(2, y, 4, REDSTONE_LAMP_OFF);
        w.set_block(4, y, 5, REDSTONE_LAMP_OFF); // side lamp must never be powered
        w.resolve_redstone();
        assert_eq!(w.get_block(2, y, 4), REDSTONE_LAMP_OFF, "idle observer emits nothing");

        // changing the watched cell (the one it faces) triggers a 0.2 s pulse
        w.set_block(5, y, 4, STONE);
        assert!(w.observers.get(&(4, y, 4)).map(|s| s.pulse > 0.0).unwrap_or(false), "pulse armed");
        w.tick_observers(0.05);
        assert_eq!(w.get_block(4, y, 4), OBSERVER_ON, "pulsing observer swaps to the lit variant");
        w.resolve_redstone();
        assert_eq!(w.dust_power_at(3, y, 4), 15, "observer powers its back cell");
        assert_eq!(w.get_block(2, y, 4), REDSTONE_LAMP_ON, "lamp behind lights up");
        assert_eq!(w.get_block(4, y, 5), REDSTONE_LAMP_OFF, "observer does not power its sides");

        // pulse expires after 0.2 s
        w.tick_observers(0.3);
        assert_eq!(w.get_block(4, y, 4), OBSERVER, "observer returns to idle");
        w.resolve_redstone();
        assert_eq!(w.get_block(2, y, 4), REDSTONE_LAMP_OFF);
        assert_eq!(w.dust_power_at(3, y, 4), 0);

        // changing a block it does NOT face does not trigger a pulse
        w.set_block(3, y, 5, STONE);
        assert!(!w.observers.get(&(4, y, 4)).map(|s| s.pulse > 0.0).unwrap_or(true), "behind/side changes ignored");
    }

    #[test]
    fn tnt_arms_from_redstone_explodes_spares_protected_and_chains() {
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(4, y, 4, TNT);
        w.set_block(5, y, 4, DIRT);
        w.set_block(6, y, 4, STONE);
        w.set_block(3, y, 4, OBSIDIAN);
        w.set_block(4, y, 2, CHEST);
        w.set_block(7, y, 4, TNT); // will be chain-armed
        w.set_block(4, y, 5, LEVER);
        w.toggle_lever(4, y, 5);
        w.resolve_redstone();
        assert_eq!(w.get_block(4, y, 4), TNT_ARMED, "powered TNT arms");
        let fuse = w.tnt_fuses.get(&(4, y, 4)).copied().unwrap_or(0.0);
        assert!((fuse - 2.5).abs() < 1e-3, "fuse is 2.5 s, got {}", fuse);
        assert!(w.tick_tnt(1.0).is_empty(), "not yet");
        let blasts = w.tick_tnt(1.6);
        assert_eq!(blasts, vec![(4, y, 4)], "TNT detonates");
        assert_eq!(w.get_block(4, y, 4), AIR);
        assert_eq!(w.get_block(5, y, 4), AIR, "dirt in radius is blown up");
        assert_eq!(w.get_block(6, y, 4), AIR, "stone in radius is blown up");
        assert_eq!(w.get_block(3, y, 4), OBSIDIAN, "obsidian survives");
        assert_eq!(w.get_block(4, y, 2), CHEST, "chests survive (no loot loss)");
        assert_eq!(w.get_block(7, y, 4), TNT_ARMED, "neighbouring TNT is chain-armed");
        let chain_fuse = w.tnt_fuses.get(&(7, y, 4)).copied().unwrap_or(0.0);
        assert!((0.45..=0.9).contains(&chain_fuse), "short chain fuse: {}", chain_fuse);
        // the chain reaction goes off barely a second later
        let more = w.tick_tnt(0.95);
        assert_eq!(more, vec![(7, y, 4)]);
        // arm_tnt only works on idle TNT
        assert!(!w.arm_tnt((7, y, 4), 1.0));
    }

    #[test]
    fn mcr9_persists_observer_facing_and_tnt_fuses() {
        use crate::player::{Player, PlayerSave};
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.set_block(4, y, 4, OBSERVER);
        w.set_component_facing(4, y, 4, 5); // -Z
        w.set_block(6, y, 4, TNT);
        assert!(w.arm_tnt((6, y, 4), 1.5));
        let p = Player::new(Vec3::new(2.5, py as f32 + 3.0, 4.5));
        let ps = PlayerSave::from_player(&p);
        let path_buf = std::env::temp_dir().join(format!("mcr_test_{}_tnt.mcr", std::process::id()));
        let path = path_buf.to_str().unwrap().to_string();
        w.save_with_nether(&path, &ps, &[], None).expect("save MCR9");
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..4], b"MCRB");
        let (mut w2, _p, _m, _o) = World::load_full(&path).expect("load MCR9");
        w2.ensure_chunk(0, 0);
        assert_eq!(w2.observers.get(&(4, y, 4)).map(|s| s.dir), Some(5), "observer facing restored");
        let fuse = w2.tnt_fuses.get(&(6, y, 4)).copied().unwrap_or(0.0);
        assert!((fuse - 1.5).abs() < 1e-3, "armed fuse restored: {}", fuse);
        assert_eq!(w2.get_block(6, y, 4), TNT_ARMED);
        w2.tick_redstone(0.0);
        let blasts = w2.tick_tnt(1.6);
        assert_eq!(blasts, vec![(6, y, 4)], "restored TNT still detonates");
        let _ = std::fs::remove_file(&path);
    }


    #[test]
    fn mcr10_roundtrip_keeps_equipped_armor() {
        use crate::items::{armor_item, ItemStack, ITEM_BOW};
        use crate::player::{Player, PlayerSave};
        let (mut w, py) = water_arena();
        let mut p = Player::new(Vec3::new(py as f32, py as f32 + 3.0, 4.5));
        p.inv.armor[0] = Some(ItemStack::new(armor_item(2, 0), 1));
        p.inv.armor[1] = Some(ItemStack::new(armor_item(1, 1), 1));
        p.inv.armor[3] = Some(ItemStack::new(ITEM_BOW, 1));
        let ps = PlayerSave::from_player(&p);
        let path_buf = std::env::temp_dir().join(format!("mcr_test_{}_armor.mcr", std::process::id()));
        let path = path_buf.to_str().unwrap().to_string();
        w.save_with_nether(&path, &ps, &[], None).expect("save MCR10");
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..4], b"MCRB", "armor save uses MCR11 magic (MCRB)");
        let (_w, ps2, _m, _o) = World::load_full(&path).expect("load MCR10");
        assert_eq!(ps2.inv.armor[0].map(|s| s.id), Some(armor_item(2, 0)));
        assert_eq!(ps2.inv.armor[1].map(|s| s.id), Some(armor_item(1, 1)));
        assert!(ps2.inv.armor[2].is_none());
        assert_eq!(ps2.inv.armor[3].map(|s| s.id), Some(ITEM_BOW));
        assert_eq!(ps2.inv.armor[3].map(|s| s.dur), Some(crate::items::BOW_DURABILITY));
        let _ = std::fs::remove_file(&path);
    }


    #[test]
    fn weather_cycles_are_deterministic_and_cover_all_kinds() {
        let mut w = World::new(42);
        let mut seen = [false; 3];
        let mut saw_ramp = false;
        for cycle in 0..60i32 {
            w.time = cycle as f64 * WEATHER_PERIOD + 150.0;
            let kind = w.weather();
            let idx = match kind {
                Weather::Clear | Weather::Fog => 0,
                Weather::Rain | Weather::Hail | Weather::Blizzard => 1,
                Weather::Thunder => 2,
            };
            seen[idx] = true;
            assert_eq!(kind, w.weather(), "weather must be stable within a cycle");
            let inten = w.precipitation_intensity();
            if matches!(kind, Weather::Clear | Weather::Fog) {
                assert_eq!(inten, 0.0);
            } else {
                assert!((inten - 1.0).abs() < 1e-4, "mid-cycle precipitation should be full, got {}", inten);
            }
            // just after the cycle boundary the ramp is near zero
            w.time = cycle as f64 * WEATHER_PERIOD + 1.0;
            if matches!(w.weather(), Weather::Rain | Weather::Thunder | Weather::Hail | Weather::Blizzard) {
                assert!(w.precipitation_intensity() < 0.1, "rain ramps in from zero");
                saw_ramp = true;
            }
        }
        assert!(seen[0] && seen[1] && seen[2], "all weather kinds should appear over cycles: {:?}", seen);
        assert!(saw_ramp, "expected a rainy cycle to check the ramp-in");
        // deterministic from the seed: a second world agrees on every cycle
        let w2 = World::new(42);
        for cycle in 0..20i32 {
            w.time = cycle as f64 * WEATHER_PERIOD + 77.0;
            let mut wr = World::new(42);
            wr.time = w.time;
            assert_eq!(w.weather(), wr.weather());
            let _ = &w2;
        }
        // override wins and the Nether never rains
        w.force_weather(Some(Weather::Rain));
        assert_eq!(w.weather(), Weather::Rain);
        w.force_weather(None);
        let mut nether = World::new_with_dimension(42, Dimension::Nether);
        assert_eq!(nether.weather(), Weather::Clear);
        nether.force_weather(Some(Weather::Thunder));
        assert_eq!(nether.precipitation_intensity(), 0.0, "no weather in the Nether");
    }

    #[test]
    fn seasons_cycle_over_a_sixteen_day_year() {
        let mut w = World::new(7);
        for (day, idx) in [(0u32, 0u8), (3, 0), (4, 1), (8, 2), (11, 2), (12, 3), (15, 3), (16, 0), (20, 1)] {
            w.time = day as f64 * DAY_LENGTH + 0.5 * DAY_LENGTH;
            assert_eq!(w.season_index(), idx, "day {} season", day);
            assert_eq!(w.season().name(), ["SPRING", "SUMMER", "AUTUMN", "WINTER"][idx as usize]);
        }
        w.time = 1.0 * DAY_LENGTH;
        assert!((w.season_progress() - 0.25).abs() < 1e-4);
        assert_eq!(w.year_count(), 0);
        w.time = 17.0 * DAY_LENGTH;
        assert_eq!(w.year_count(), 1);
        assert_eq!(w.season(), Season::Spring);
        w.time = 20.0 * DAY_LENGTH;
        assert_eq!(w.season(), Season::Summer);
    }

    #[test]
    fn season_changes_weather_and_snow() {
        let mut w = World::new(42);
        // winter rain cycle in a temperate biome falls as snow
        let mut found_plains = false;
        w.time = 12.0 * DAY_LENGTH + 150.0; // winter
        w.force_weather(Some(Weather::Rain));
        for x in (0..1400).step_by(16) {
            for z in (0..1400).step_by(16) {
                if w.column_info(x, z).biome == Biome::Plains {
                    assert_eq!(w.precip_at(x, z), Precip::Snow, "winter precip should be snow");
                    found_plains = true;
                }
            }
        }
        assert!(found_plains, "test world should contain plains");
        // spring rain cycle is liquid rain again
        w.time = 150.0;
        for x in (0..1400).step_by(16) {
            for z in (0..1400).step_by(16) {
                if w.column_info(x, z).biome == Biome::Plains {
                    assert_eq!(w.precip_at(x, z), Precip::Rain);
                }
            }
        }
        // fog is weather without precipitation
        w.force_weather(Some(Weather::Fog));
        assert!(w.is_foggy());
        assert_eq!(w.precipitation_intensity(), 0.0);
        let (px, pz) = {
            let mut p = None;
            'f: for x in (0..1400).step_by(16) {
                for z in (0..1400).step_by(16) {
                    if w.column_info(x, z).biome == Biome::Plains {
                        p = Some((x, z));
                        break 'f;
                    }
                }
            }
            p.unwrap()
        };
        assert_eq!(w.precip_at(px, pz), Precip::None);
        w.force_weather(None);
        // deterministic seasons/weather on a fresh world with the same seed/time
        let mut a = World::new(99);
        a.time = 9.0 * DAY_LENGTH + 3.0 * WEATHER_PERIOD + 100.0;
        let mut b = World::new(99);
        b.time = a.time;
        assert_eq!(a.season(), b.season());
        assert_eq!(a.weather(), b.weather());
    }

    #[test]
    fn planted_crops_grow_through_stages_and_save() {
        use crate::block::{CARROT_0, CARROT_2, FARMLAND, WHEAT_0, WHEAT_2};
        let mut w = World::new(11);
        // flatten a small area and plant wheat on farmland; quicken with summer + daylight
        w.time = 5.0 * DAY_LENGTH + 0.5 * DAY_LENGTH; // summer noon
        let (x, z) = (8, 8);
        w.ensure_chunk(0, 0);
        w.set_block(x, 80, z, FARMLAND);
        w.set_block(x, 81, z, WHEAT_0);
        w.crop_growth.insert((x, 81, z), 0.0);
        let mut grew_to_2 = false;
        for _ in 0..200 {
            let ch = w.tick_crops(0.25);
            if w.get_block(x, 81, z) == WHEAT_2 {
                grew_to_2 = true;
                assert!(ch.iter().any(|&(p, id)| p == (x, 81, z) && id == WHEAT_2));
                break;
            }
        }
        assert!(grew_to_2, "wheat should ripen on farmland");
        assert!(!w.crop_growth.contains_key(&(x, 81, z)), "ripe crops stop ticking");
        // a carrot sprout without farmland grows much slower and does not vanish
        w.set_block(x + 2, 80, z, crate::block::DIRT);
        w.set_block(x + 2, 81, z, CARROT_0);
        w.crop_growth.insert((x + 2, 81, z), 0.0);
        for _ in 0..8 {
            w.tick_crops(0.25);
        }
        assert_eq!(w.get_block(x + 2, 81, z), CARROT_0, "off-farm crops grow slowly");
        // save roundtrip keeps the growth timers
        w.crop_growth.insert((x + 2, 81, z), 7.5);
        let pl = crate::player::Player::new(w.spawn);
        let data = w.encode_save(&crate::player::PlayerSave::from_player(&pl), &[]);
        let dir = std::env::temp_dir().join(format!("mcr_crop_save_{}.bin", std::process::id()));
        std::fs::write(&dir, &data).unwrap();
        let (mut loaded, _, _, _) = World::load_full(dir.to_str().unwrap()).unwrap();
        let _ = std::fs::remove_file(&dir);
        loaded.ensure_chunk(0, 0);
        assert_eq!(loaded.get_block(x, 81, z), WHEAT_2);
        assert_eq!(loaded.crop_growth.get(&(x + 2, 81, z)).copied(), Some(7.5));
        assert_eq!(CARROT_2 - CARROT_0, 2);
    }

    #[test]
    fn accessories_save_roundtrip() {
        let w = World::new(5);
        let mut p = crate::player::Player::new(w.spawn);
        p.inv.accessories[0] = Some(crate::items::ItemStack::new(crate::items::ITEM_RING_HASTE, 1));
        p.inv.accessories[1] = Some(crate::items::ItemStack::new(crate::items::ITEM_RING_FORTUNE, 1));
        p.inv.accessories[2] = Some(crate::items::ItemStack::new(crate::items::ITEM_AMULET_WARD, 1));
        p.inv.accessories[3] = Some(crate::items::ItemStack::new(crate::items::ITEM_BELT_FEATHER, 1));
        let ps = crate::player::PlayerSave::from_player(&p);
        let data = w.encode_save(&ps, &[]);
        let path = std::env::temp_dir().join(format!("mcr_acc_save_{}.bin", std::process::id()));
        std::fs::write(&path, &data).unwrap();
        let (_, loaded, _, _) = World::load_full(path.to_str().unwrap()).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded.inv.accessories[0].map(|s| s.id), Some(crate::items::ITEM_RING_HASTE));
        assert_eq!(loaded.inv.accessories[1].map(|s| s.id), Some(crate::items::ITEM_RING_FORTUNE));
        assert_eq!(loaded.inv.accessories[2].map(|s| s.id), Some(crate::items::ITEM_AMULET_WARD));
        assert_eq!(loaded.inv.accessories[3].map(|s| s.id), Some(crate::items::ITEM_BELT_FEATHER));
    }

    #[test]
    fn conveyor_facings_save_roundtrip() {
        let mut w = World::new(9);
        w.ensure_chunk(0, 0);
        w.set_block(5, 90, 5, CONVEYOR);
        w.set_component_facing(5, 90, 5, 0);
        w.set_block(7, 90, 5, CONVEYOR);
        w.set_component_facing(7, 90, 5, 4);
        assert_eq!(w.conveyors.get(&(5, 90, 5)).copied(), Some(0));
        assert_eq!(w.conveyors.get(&(7, 90, 5)).copied(), Some(2));
        let pl = crate::player::Player::new(w.spawn);
        let data = w.encode_save(&crate::player::PlayerSave::from_player(&pl), &[]);
        let path = std::env::temp_dir().join(format!("mcr_conveyor_save_{}.bin", std::process::id()));
        std::fs::write(&path, &data).unwrap();
        let (loaded, _, _, _) = World::load_full(path.to_str().unwrap()).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded.conveyors.get(&(5, 90, 5)).copied(), Some(0));
        assert_eq!(loaded.conveyors.get(&(7, 90, 5)).copied(), Some(2));
    }

    #[test]
    fn level_and_skills_save_roundtrip() {
        let w = World::new(8);
        let mut p = crate::player::Player::new(w.spawn);
        p.add_xp(500.0);
        p.skills[crate::player::SKILL_MIGHT] = 4;
        p.skills[crate::player::SKILL_FORTUNE] = 2;
        let before = (p.level, p.skill_points, p.skills);
        let ps = crate::player::PlayerSave::from_player(&p);
        let data = w.encode_save(&ps, &[]);
        let path = std::env::temp_dir().join(format!("mcr_skill_save_{}.bin", std::process::id()));
        std::fs::write(&path, &data).unwrap();
        let (_, loaded, _, _) = World::load_full(path.to_str().unwrap()).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!((loaded.level, loaded.skill_points, loaded.skills), before);
    }

    #[test]
    fn runes_and_new_enchants_save_roundtrip() {
        let w = World::new(6);
        let mut p = crate::player::Player::new(w.spawn);
        p.inv.runes[0] = Some(crate::items::ItemStack::new(crate::items::ITEM_RUNE_FIRE, 1));
        p.inv.runes[1] = Some(crate::items::ItemStack::new(crate::items::ITEM_RUNE_FROST, 1));
        p.inv.runes[2] = Some(crate::items::ItemStack::new(crate::items::ITEM_RUNE_STORM, 1));
        let mut sword = crate::items::ItemStack::new(crate::items::ITEM_SOULBLADE, 1);
        crate::items::set_ench_level(&mut sword, crate::items::ENCH_LIFESTEAL, 2);
        crate::items::set_ench_level(&mut sword, crate::items::ENCH_SWIFT, 3);
        p.inv.slots[0] = Some(sword);
        let ps = crate::player::PlayerSave::from_player(&p);
        let data = w.encode_save(&ps, &[]);
        let path = std::env::temp_dir().join(format!("mcr_rune_save_{}.bin", std::process::id()));
        std::fs::write(&path, &data).unwrap();
        let (_, loaded, _, _) = World::load_full(path.to_str().unwrap()).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded.inv.runes[0].map(|s| s.id), Some(crate::items::ITEM_RUNE_FIRE));
        assert_eq!(loaded.inv.runes[2].map(|s| s.id), Some(crate::items::ITEM_RUNE_STORM));
        let st = loaded.inv.slots[0].unwrap();
        assert_eq!(crate::items::ench_level(&st, crate::items::ENCH_LIFESTEAL), 2);
        assert_eq!(crate::items::ench_level(&st, crate::items::ENCH_SWIFT), 3);
    }

    #[test]
    fn volcanic_wastes_and_golden_steppe_generate_with_features() {
        let mut samples: HashMap<&'static str, (u32, i32, i32)> = HashMap::new();
        'seeds: for seed in [1u32, 42, 777, 31337, 20261214, 99, 123, 2024] {
            let w = World::new(seed);
            for z in (-2600..=2600).step_by(80) {
                for x in (-2600..=2600).step_by(80) {
                    let b = w.column_info(x, z).biome;
                    if matches!(b, Biome::VolcanicWastes | Biome::GoldenSteppe) {
                        samples.entry(b.name()).or_insert((seed, x, z));
                    }
                }
                if samples.len() == 2 {
                    break 'seeds;
                }
            }
        }
        assert!(samples.contains_key("Volcanic Wastes"), "no volcanic wastes found");
        assert!(samples.contains_key("Golden Steppe"), "no golden steppe found");
        let count_features = |name: &str| -> HashMap<u8, usize> {
            let (seed, sx, sz) = samples[name];
            let mut w = World::new(seed);
            let (cx0, cz0) = (sx >> 4, sz >> 4);
            for dz in -3..=3 {
                for dx in -3..=3 {
                    w.ensure_chunk(cx0 + dx, cz0 + dz);
                }
            }
            let mut counts: HashMap<u8, usize> = HashMap::new();
            for ch in w.chunks.values() {
                for &b in ch.blocks.iter() {
                    *counts.entry(b).or_default() += 1;
                }
            }
            counts
        };
        let v = count_features("Volcanic Wastes");
        assert!(v.get(&STONE).copied().unwrap_or(0) > 2000, "volcanic wastes should be rocky: {:?}", v.get(&STONE));
        assert!(v.get(&OBSIDIAN).copied().unwrap_or(0) + v.get(&GRAVEL).copied().unwrap_or(0) > 50);
        assert!(v.get(&DEAD_BUSH).copied().unwrap_or(0) > 2, "volcanic dead bushes expected");
        let g = count_features("Golden Steppe");
        assert!(g.get(&DRY_GRASS).copied().unwrap_or(0) > 50, "golden steppe needs dry grass, got {:?}", g.get(&DRY_GRASS));
        assert!(g.get(&DANDELION).copied().unwrap_or(0) > 10, "golden steppe needs dandelions");
        assert!(g.get(&SAVANNA_GRASS).copied().unwrap_or(0) > 20 || g.get(&GRASS).copied().unwrap_or(0) > 200);
    }

    #[test]
    fn marble_and_slate_veins_generate_underground() {
        let mut w = World::new(42);
        for cz in 0..3 {
            for cx in 0..3 {
                w.ensure_chunk(cx, cz);
            }
        }
        let (mut marble, mut slate) = (0usize, 0usize);
        for cz in 0..3 {
            for cx in 0..3 {
                if let Some(ch) = w.chunks.get(&(cx, cz)) {
                    for &b in &ch.blocks {
                        if b == MARBLE { marble += 1; }
                        if b == SLATE { slate += 1; }
                    }
                }
            }
        }
        assert!(marble > 20, "expected marble veins in generated chunks, got {marble}");
        assert!(slate > 20, "expected slate veins in generated chunks, got {slate}");
    }

    #[test]
    fn trading_posts_and_hermit_huts_generate() {
        let mut post = None;
        'ps: for seed in [1u32, 42, 777, 31337, 20261214, 99, 123, 2024, 5, 13, 7, 21, 88, 314] {
            let w = World::new(seed);
            for gz in -3..=3 {
                for gx in -3..=3 {
                    if let Some(site) = w.tradepost_site(gx, gz) {
                        assert_eq!(Some(site), w.tradepost_site(gx, gz), "tradepost site deterministic");
                        post = Some((seed, site));
                        break 'ps;
                    }
                }
            }
        }
        let (seed, (wx, wz, y0)) = post.expect("no tradepost site found");
        let mut w = World::new(seed);
        for dz in -1..=1 {
            for dx in -1..=1 {
                w.ensure_chunk((wx >> 4) + dx, (wz >> 4) + dz);
            }
        }
        let (mut logs, mut tables, mut barrels, mut chests, mut wool) = (0, 0, 0, 0, 0);
        for z in (wz - 4)..=(wz + 4) {
            for x in (wx - 4)..=(wx + 4) {
                for y in (y0 + 1)..=(y0 + 6) {
                    match w.get_block(x, y, z) {
                        OAK_LOG => logs += 1,
                        TABLE | OAK_SLAB => tables += 1,
                        BARREL => barrels += 1,
                        CHEST => chests += 1,
                        WOOL_WHITE | WOOL_RED => wool += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(logs >= 12 && tables >= 3 && barrels == 2 && chests == 1 && wool > 20, "tradepost: logs {logs} tables {tables} barrels {barrels} chests {chests} wool {wool}");

        let mut hut = None;
        'hs: for seed in [1u32, 42, 777, 31337, 20261214, 99, 123, 2024, 5, 13, 7, 21, 88, 314] {
            let w = World::new(seed);
            for gz in -3..=3 {
                for gx in -3..=3 {
                    if let Some(site) = w.hermit_site(gx, gz) {
                        assert_eq!(Some(site), w.hermit_site(gx, gz), "hermit site deterministic");
                        hut = Some((seed, site));
                        break 'hs;
                    }
                }
            }
        }
        let (seed, (hx, hz, hy)) = hut.expect("no hermit site found");
        let mut w = World::new(seed);
        for dz in -1..=1 {
            for dx in -1..=1 {
                w.ensure_chunk((hx >> 4) + dx, (hz >> 4) + dz);
            }
        }
        let (mut logs, mut planks, mut chests, mut furnaces) = (0, 0, 0, 0);
        for z in (hz - 3)..=(hz + 3) {
            for x in (hx - 3)..=(hx + 3) {
                for y in (hy + 1)..=(hy + 4) {
                    match w.get_block(x, y, z) {
                        OAK_LOG => logs += 1,
                        OAK_PLANKS => planks += 1,
                        CHEST => chests += 1,
                        FURNACE => furnaces += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(logs >= 8 && planks >= 8 && chests == 1 && furnaces == 1, "hermit hut: logs {logs} planks {planks} chests {chests} furnaces {furnaces}");
    }

    #[test]
    fn crystal_vault_and_deep_forge_generate_with_chests() {
        let mut vault = None;
        'vs: for seed in [1u32, 42, 777, 31337, 20261214, 99, 123, 2024, 5, 13, 7, 21, 88, 314] {
            let w = World::new(seed);
            for gz in -3..=3 {
                for gx in -3..=3 {
                    if let Some(site) = w.crystal_vault_site(gx, gz) {
                        assert_eq!(Some(site), w.crystal_vault_site(gx, gz), "vault site deterministic");
                        vault = Some((seed, site));
                        break 'vs;
                    }
                }
            }
        }
        let (seed, (wx, wz, wy)) = vault.expect("no crystal vault site found");
        let mut w = World::new(seed);
        for dz in -1..=1 {
            for dx in -1..=1 {
                w.ensure_chunk((wx >> 4) + dx, (wz >> 4) + dz);
            }
        }
        let (mut amethyst, mut geode, mut chests) = (0, 0, 0);
        for z in (wz - 6)..=(wz + 6) {
            for x in (wx - 6)..=(wx + 6) {
                for y in (wy - 1)..=(wy + 5) {
                    match w.get_block(x, y, z) {
                        AMETHYST_BLOCK => amethyst += 1,
                        GEODE_SHELL => geode += 1,
                        CHEST => chests += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(amethyst >= 8 && geode >= 20 && chests == 2, "vault: amethyst {amethyst} geode {geode} chests {chests}");
        assert!(w.vault_contains(wx, wz));

        let mut forge = None;
        'fs: for seed in [1u32, 42, 777, 31337, 20261214, 99, 123, 2024, 5, 13, 7, 21, 88, 314] {
            let w = World::new(seed);
            for gz in -3..=3 {
                for gx in -3..=3 {
                    if let Some(site) = w.deep_forge_site(gx, gz) {
                        assert_eq!(Some(site), w.deep_forge_site(gx, gz), "forge site deterministic");
                        forge = Some((seed, site));
                        break 'fs;
                    }
                }
            }
        }
        let (seed, (fx, fz, fy)) = forge.expect("no deep forge site found");
        let mut w = World::new(seed);
        for dz in -1..=1 {
            for dx in -1..=1 {
                w.ensure_chunk((fx >> 4) + dx, (fz >> 4) + dz);
            }
        }
        let (mut bricks, mut lava, mut chests, mut anvils) = (0, 0, 0, 0);
        for z in (fz - 4)..=(fz + 4) {
            for x in (fx - 4)..=(fx + 4) {
                for y in (fy - 1)..=(fy + 4) {
                    match w.get_block(x, y, z) {
                        STONE_BRICKS => bricks += 1,
                        LAVA => lava += 1,
                        CHEST => chests += 1,
                        ANVIL => anvils += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(bricks >= 30 && lava >= 4 && chests == 1 && anvils == 1, "deep forge: bricks {bricks} lava {lava} chests {chests} anvils {anvils}");
        assert!(w.deep_forge_contains(fx, fz));
    }

    #[test]
    fn colosseum_generates_with_trial_altar() {
        let mut found = None;
        'scan: for seed in [1u32, 42, 777, 31337, 20261214, 99, 123, 2024, 5, 13, 7, 21, 88, 314] {
            let w = World::new(seed);
            for gz in -3..=3 {
                for gx in -3..=3 {
                    if let Some(site) = w.colosseum_site(gx, gz) {
                        assert_eq!(Some(site), w.colosseum_site(gx, gz), "colosseum site deterministic");
                        found = Some((seed, site));
                        break 'scan;
                    }
                }
            }
        }
        let (seed, (wx, wz, y0)) = found.expect("no colosseum site found");
        let mut w = World::new(seed);
        for dz in -1..=1 {
            for dx in -1..=1 {
                w.ensure_chunk((wx >> 4) + dx, (wz >> 4) + dz);
            }
        }
        let (mut bricks, mut altars, mut gold) = (0, 0, 0);
        for z in (wz - 7)..=(wz + 7) {
            for x in (wx - 7)..=(wx + 7) {
                for y in (y0 + 1)..=(y0 + 7) {
                    match w.get_block(x, y, z) {
                        STONE_BRICKS => bricks += 1,
                        TRIAL_ALTAR => altars += 1,
                        GOLD_BLOCK => gold += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(bricks >= 40 && altars == 1 && gold >= 4, "colosseum: bricks {bricks} altars {altars} gold {gold}");
        assert_eq!(w.get_block(wx, y0 + 1, wz), TRIAL_ALTAR);
    }

    #[test]
    fn sunken_ruins_generate_with_chest() {
        let mut found = None;
        'scan: for seed in [1u32, 42, 777, 31337, 20261214, 99, 123, 2024, 5, 13, 7, 21, 88, 314] {
            let w = World::new(seed);
            for gz in -3..=3 {
                for gx in -3..=3 {
                    if let Some(site) = w.ruins_site(gx, gz) {
                        assert_eq!(Some(site), w.ruins_site(gx, gz), "ruins site deterministic");
                        found = Some((seed, site));
                        break 'scan;
                    }
                }
            }
        }
        let (seed, (wx, wz, y0)) = found.expect("no ruins site found");
        let mut w = World::new(seed);
        for dz in -1..=1 {
            for dx in -1..=1 {
                w.ensure_chunk((wx >> 4) + dx, (wz >> 4) + dz);
            }
        }
        let (mut bricks, mut lanterns, mut chests) = (0, 0, 0);
        for z in (wz - 4)..=(wz + 4) {
            for x in (wx - 4)..=(wx + 4) {
                for y in (y0 + 1)..=(y0 + 6) {
                    match w.get_block(x, y, z) {
                        STONE_BRICKS | MOSSY_COBBLE => bricks += 1,
                        SEA_LANTERN => lanterns += 1,
                        CHEST => chests += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(bricks >= 10 && lanterns >= 1 && chests == 1, "ruins: bricks {bricks} lanterns {lanterns} chests {chests}");
        assert!(w.ruins_contains(wx, wz) && !w.ruins_contains(wx + 60, wz + 60));
    }

    #[test]
    fn obsidian_forge_and_nomad_camp_generate_with_chests() {
        let find = |f: &dyn Fn(&World, i32, i32) -> Option<(i32, i32, i32)>| -> Option<(u32, (i32, i32, i32))> {
            for seed in [1u32, 42, 777, 31337, 20261214, 99, 123, 2024, 5, 13] {
                let w = World::new(seed);
                for gz in -3..=3 {
                    for gx in -3..=3 {
                        if let Some(site) = f(&w, gx, gz) {
                            return Some((seed, site));
                        }
                    }
                }
            }
            None
        };
        let (seed, (wx, wz, y0)) = find(&|w, gx, gz| w.forge_site(gx, gz)).expect("no forge site");
        let mut w = World::new(seed);
        for dz in -1..=1 {
            for dx in -1..=1 {
                w.ensure_chunk((wx >> 4) + dx, (wz >> 4) + dz);
            }
        }
        let (mut obs, mut lava, mut chests, mut anvils) = (0, 0, 0, 0);
        for z in (wz - 4)..=(wz + 4) {
            for x in (wx - 4)..=(wx + 4) {
                for y in (y0 - 1)..=(y0 + 6) {
                    match w.get_block(x, y, z) {
                        OBSIDIAN => obs += 1,
                        LAVA => lava += 1,
                        CHEST => chests += 1,
                        ANVIL => anvils += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(obs >= 10 && lava >= 4 && chests == 1 && anvils == 1, "forge: obs {obs} lava {lava} chests {chests} anvils {anvils}");
        assert!(w.forge_contains(wx, wz));

        let (seed, (cx, cz, c0)) = find(&|w, gx, gz| w.camp_site(gx, gz)).expect("no camp site");
        let mut w = World::new(seed);
        for dz in -1..=1 {
            for dx in -1..=1 {
                w.ensure_chunk((cx >> 4) + dx, (cz >> 4) + dz);
            }
        }
        let (mut wool, mut fence, mut chests) = (0, 0, 0);
        for z in (cz - 4)..=(cz + 4) {
            for x in (cx - 4)..=(cx + 4) {
                for y in (c0 + 1)..=(c0 + 4) {
                    match w.get_block(x, y, z) {
                        WOOL_WHITE | WOOL_ORANGE | WOOL_YELLOW => wool += 1,
                        OAK_FENCE => fence += 1,
                        CHEST => chests += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(wool > 20 && fence >= 4 && chests == 1, "camp: wool {wool} fence {fence} chests {chests}");
        assert!(w.camp_contains(cx, cz));
    }

    #[test]
    fn ancient_crypt_and_trial_arena_generate_with_chests() {
        // --- Ancient Crypt ---
        let mut crypt = None;
        'cs: for seed in [1u32, 42, 777, 31337, 20261214, 99, 123, 2024, 5, 13, 7, 21, 88, 314] {
            let w = World::new(seed);
            for gz in -3..=3 {
                for gx in -3..=3 {
                    if let Some(site) = w.crypt_site(gx, gz) {
                        assert_eq!(Some(site), w.crypt_site(gx, gz), "crypt site deterministic");
                        crypt = Some((seed, site));
                        break 'cs;
                    }
                }
            }
        }
        let (seed, (wx, wz, y0)) = crypt.expect("no crypt site found");
        let mut w = World::new(seed);
        for dz in -1..=1 {
            for dx in -1..=1 {
                w.ensure_chunk((wx >> 4) + dx, (wz >> 4) + dz);
            }
        }
        let (mut bricks, mut obs, mut chests) = (0, 0, 0);
        for z in (wz - 6)..=(wz + 6) {
            for x in (wx - 6)..=(wx + 6) {
                for y in (y0 + 1)..=(y0 + 10) {
                    match w.get_block(x, y, z) {
                        STONE_BRICKS => bricks += 1,
                        OBSIDIAN => obs += 1,
                        CHEST => chests += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(bricks > 100 && obs >= 5 && chests == 1, "crypt blocks: bricks {bricks} obs {obs} chests {chests}");
        assert!(w.crypt_contains(wx, wz) && !w.crypt_contains(wx + 40, wz + 40));

        // --- Trial Arena ---
        let mut arena = None;
        'arena: for seed in [1u32, 42, 777, 31337, 20261214, 99, 123, 2024, 5, 13, 7, 21, 88, 314] {
            let w = World::new(seed);
            for gz in -3..=3 {
                for gx in -3..=3 {
                    if let Some(site) = w.arena_site(gx, gz) {
                        assert_eq!(Some(site), w.arena_site(gx, gz), "arena site deterministic");
                        arena = Some((seed, site));
                        break 'arena;
                    }
                }
            }
        }
        let (seed, (ax, az, ay)) = arena.expect("no arena site found");
        let mut w = World::new(seed);
        for dz in -1..=1 {
            for dx in -1..=1 {
                w.ensure_chunk((ax >> 4) + dx, (az >> 4) + dz);
            }
        }
        let (mut sand, mut gold, mut chests) = (0, 0, 0);
        for z in (az - 8)..=(az + 8) {
            for x in (ax - 8)..=(ax + 8) {
                for y in (ay + 1)..=(ay + 7) {
                    match w.get_block(x, y, z) {
                        SANDSTONE => sand += 1,
                        GOLD_BLOCK => gold += 1,
                        CHEST => chests += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(sand > 50 && gold >= 5 && chests == 1, "arena blocks: sand {sand} gold {gold} chests {chests}");
        assert!(w.arena_contains(ax, az) && !w.arena_contains(ax + 60, az + 60));
    }

    #[test]
    fn blizzard_hail_and_seasonal_ice() {
        let mut w = World::new(42);
        // scan once for a plains and a desert column
        let mut plains = None;
        let mut desert = None;
        'scan: for z in (0..1600).step_by(24) {
            for x in (0..1600).step_by(24) {
                match w.column_info(x, z).biome {
                    Biome::Plains if plains.is_none() => plains = Some((x, z)),
                    Biome::Desert if desert.is_none() => desert = Some((x, z)),
                    _ => {}
                }
                if plains.is_some() && desert.is_some() {
                    break 'scan;
                }
            }
        }
        let plains = plains.expect("plains");
        let desert = desert.expect("desert");
        // winter blizzard: snow everywhere except dry biomes
        w.time = 12.0 * DAY_LENGTH + 150.0;
        w.force_weather(Some(Weather::Blizzard));
        assert!(w.is_blizzard());
        assert_eq!(w.precip_at(plains.0, plains.1), Precip::Snow);
        assert_eq!(w.precip_at(desert.0, desert.1), Precip::None);
        assert!(w.precipitation_intensity() > 0.0);
        // spring hail: falls as rain-type precip in temperate biomes, none in desert
        w.time = 150.0;
        w.force_weather(Some(Weather::Hail));
        assert!(w.is_hail());
        assert_eq!(w.precip_at(plains.0, plains.1), Precip::Rain);
        assert_eq!(w.precip_at(desert.0, desert.1), Precip::None);
        w.force_weather(None);
        // seasonal ice: winter freezes exposed water near the player, spring thaws it back
        let mut w = World::new(7);
        w.ensure_chunk(0, 0);
        w.time = 12.5 * DAY_LENGTH;
        for z in 4..=12 {
            for x in 4..=12 {
                for y in 88..=92 {
                    w.set_block(x, y, z, AIR);
                }
                w.set_block(x, 89, z, STONE);
                w.set_block(x, 90, z, WATER);
                w.set_block(x, 91, z, AIR);
            }
        }
        w.tick_seasonal_ice(8, 90, 8, 6);
        assert!(!w.frozen_ice.is_empty(), "winter should freeze some exposed water cells");
        let frozen = *w.frozen_ice.iter().next().unwrap();
        assert_eq!(w.get_block(frozen.0, frozen.1, frozen.2), ICE);
        // save roundtrip keeps frozen cells
        let pl = crate::player::Player::new(w.spawn);
        let data = w.encode_save(&crate::player::PlayerSave::from_player(&pl), &[]);
        let path = std::env::temp_dir().join(format!("mcr_ice_save_{}.bin", std::process::id()));
        std::fs::write(&path, &data).unwrap();
        let (mut loaded, _, _, _) = World::load_full(path.to_str().unwrap()).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(loaded.frozen_ice.contains(&frozen));
        // spring thaw: tracked ice returns to water
        loaded.ensure_chunk(0, 0);
        loaded.time = 0.5 * DAY_LENGTH;
        let changes = loaded.tick_seasonal_ice(8, 90, 8, 6);
        assert_eq!(loaded.get_block(frozen.0, frozen.1, frozen.2), WATER);
        assert!(changes.iter().any(|&(p, id)| p == frozen && id == WATER));
        assert!(loaded.frozen_ice.is_empty());
    }

    #[test]
    fn precipitation_depends_on_biome() {
        let mut w = World::new(42);
        w.force_weather(Some(Weather::Rain));
        w.time = 150.0;
        let mut found_plains = false;
        let mut found_desert = false;
        let mut found_snowy = false;
        let mut found_savanna = false;
        let mut found_taiga = false;
        'scan: for x in (0..1400).step_by(12) {
            for z in (0..1400).step_by(12) {
                match w.column_info(x, z).biome {
                    Biome::Plains if !found_plains => {
                        found_plains = true;
                        assert_eq!(w.precip_at(x, z), Precip::Rain);
                    }
                    Biome::Desert if !found_desert => {
                        found_desert = true;
                        assert_eq!(w.precip_at(x, z), Precip::None, "deserts are dry");
                    }
                    Biome::Snowy if !found_snowy => {
                        found_snowy = true;
                        assert_eq!(w.precip_at(x, z), Precip::Snow, "snowy biomes get snow");
                    }
                    Biome::Savanna if !found_savanna => {
                        found_savanna = true;
                        assert_eq!(w.precip_at(x, z), Precip::None, "savanna is dry");
                    }
                    Biome::Taiga if !found_taiga => {
                        found_taiga = true;
                        assert_eq!(w.precip_at(x, z), Precip::Snow, "taiga gets snow");
                    }
                    _ => {}
                }
                if found_plains && found_desert && found_snowy && found_savanna && found_taiga {
                    break 'scan;
                }
            }
        }
        assert!(found_plains, "no plains found");
        assert!(found_desert, "no desert found");
        assert!(found_snowy || found_taiga, "no cold biome found");
    }

    #[test]
    fn rain_extinguishes_exposed_fire_and_lightning_ignites_surface() {
        let (mut w, py) = water_arena();
        let y = py + 1;
        w.force_weather(Some(Weather::Rain));
        w.time = 150.0; // mid-cycle -> full intensity
        assert!(w.precipitation_intensity() > 0.9);
        assert!(w.ignite_at(4, y, 4, (4, py, 4)));
        w.tick_fire(0.8);
        assert_eq!(w.get_block(4, y, 4), AIR, "rain puts out fire open to the sky");

        // fire under a roof survives the rain
        w.set_block(4, y + 3, 4, STONE);
        assert!(w.ignite_at(4, y, 4, (4, py, 4)));
        w.tick_fire(0.8);
        assert_eq!(w.get_block(4, y, 4), FIRE, "roofed fire is sheltered from the rain");
        w.force_weather(Some(Weather::Clear));

        // lightning needs a loaded chunk with precipitation and ignites the surface
        w.force_weather(Some(Weather::Thunder));
        w.time = 150.0;
        assert!(w.strike_lightning(400, 400).is_none(), "unloaded chunk -> no strike");
        let hit = w.strike_lightning(5, 5).expect("strike in loaded chunk");
        assert_eq!(hit, (5, py + 1, 5), "impact sits on the platform surface");
        assert_eq!(w.get_block(hit.0, hit.1, hit.2), FIRE, "lightning ignites a fire");
        let mut nether = World::new_with_dimension(42, Dimension::Nether);
        nether.ensure_chunk(0, 0);
        assert!(nether.strike_lightning(4, 4).is_none(), "no lightning in the Nether");
    }


    #[test]
    fn new_biomes_generate_with_their_features() {
        let mut samples: HashMap<&'static str, (u32, i32, i32)> = HashMap::new();
        let mut seen = HashSet::new();
        'seeds: for seed in [1u32, 42, 777, 31337, 20261214, 99, 123, 2024] {
            let w = World::new(seed);
            for z in (-2600..=2600).step_by(40) {
                for x in (-2600..=2600).step_by(40) {
                    let b = w.column_info(x, z).biome;
                    match b {
                        Biome::Swamp | Biome::DarkForest | Biome::BambooJungle => {
                            seen.insert(b);
                            samples.entry(b.name()).or_insert((seed, x, z));
                        }
                        _ => {}
                    }
                }
                if seen.len() == 3 {
                    break 'seeds;
                }
            }
        }
        assert!(seen.contains(&Biome::Swamp), "no swamp found across seeds");
        assert!(seen.contains(&Biome::DarkForest), "no dark forest found across seeds");
        assert!(seen.contains(&Biome::BambooJungle), "no bamboo jungle found across seeds");
        let count_features = |name: &str| -> HashMap<u8, usize> {
            let (seed, sx, sz) = samples[name];
            let mut w = World::new(seed);
            let (cx0, cz0) = (sx >> 4, sz >> 4);
            for dz in -4..=4 {
                for dx in -4..=4 {
                    w.ensure_chunk(cx0 + dx, cz0 + dz);
                }
            }
            let mut counts: HashMap<u8, usize> = HashMap::new();
            for ch in w.chunks.values() {
                for &b in ch.blocks.iter() {
                    *counts.entry(b).or_default() += 1;
                }
            }
            counts
        };
        let swamp = count_features("Swamp");
        assert!(swamp.get(&MUD).copied().unwrap_or(0) > 20, "swamp should have mud patches");
        assert!(swamp.get(&WATER).copied().unwrap_or(0) > 50, "swamp should have shallow pools");
        assert!(swamp.get(&OAK_LEAVES).copied().unwrap_or(0) > 50, "swamp oaks expected");
        let dark = count_features("Dark Forest");
        assert!(dark.get(&MUSHROOM_STEM).copied().unwrap_or(0) > 5, "giant mushroom stems expected");
        let caps = dark.get(&MUSHROOM_CAP_RED).copied().unwrap_or(0) + dark.get(&MUSHROOM_CAP_BROWN).copied().unwrap_or(0);
        assert!(caps > 10, "giant mushroom caps expected, got {}", caps);
        assert!(dark.get(&PODZOL).copied().unwrap_or(0) > 100, "dark forest floor is podzol");
        let bamboo = count_features("Bamboo Jungle");
        assert!(bamboo.get(&BAMBOO).copied().unwrap_or(0) > 100, "bamboo stalks expected, got {:?}", bamboo.get(&BAMBOO));
    }

    #[test]
    fn new_structures_generate_with_loot_chests() {
        // --- swamp hut ---
        let mut hut = None;
        'hut_scan: for seed in [1u32, 42, 777, 31337, 20261214, 99, 123, 2024, 5, 13] {
            let w = World::new(seed);
            for gz in -4..=4 {
                for gx in -4..=4 {
                    if let Some(site) = w.swamp_hut_site(gx, gz) {
                        assert_eq!(Some(site), w.swamp_hut_site(gx, gz), "site finder deterministic");
                        hut = Some((seed, site));
                        break 'hut_scan;
                    }
                }
            }
        }
        let (seed, (wx, wz, gy)) = hut.expect("no swamp hut site found");
        let mut w = World::new(seed);
        for dz in -1..=1 {
            for dx in -1..=1 {
                w.ensure_chunk((wx >> 4) + dx, (wz >> 4) + dz);
            }
        }
        // concrete blocks may land in an adjacent chunk; scan the footprint for structure blocks
        let mut has_planks = false;
        let mut has_log = false;
        let mut has_chest = false;
        for z in (wz - 3)..=(wz + 3) {
            for x in (wx - 3)..=(wx + 3) {
                for y in gy..=(gy + 10) {
                    match w.get_block(x, y, z) {
                        OAK_PLANKS => has_planks = true,
                        OAK_LOG => has_log = true,
                        CHEST => has_chest = true,
                        _ => {}
                    }
                }
            }
        }
        assert!(has_planks && has_log && has_chest, "swamp hut blocks missing (planks {has_planks}, log {has_log}, chest {has_chest})");

        // --- woodland mansion ---
        let mut man = None;
        'man_scan: for seed in [1u32, 42, 777, 31337, 20261214, 99, 123, 2024, 5, 13, 7, 21] {
            let w = World::new(seed);
            for gz in -3..=3 {
                for gx in -3..=3 {
                    if let Some(site) = w.mansion_site(gx, gz) {
                        assert_eq!(Some(site), w.mansion_site(gx, gz), "mansion site deterministic");
                        man = Some((seed, site));
                        break 'man_scan;
                    }
                }
            }
        }
        let (seed, (wx, wz, gy)) = man.expect("no mansion site found");
        let mut w = World::new(seed);
        for dz in -2..=2 {
            for dx in -2..=2 {
                w.ensure_chunk((wx >> 4) + dx, (wz >> 4) + dz);
            }
        }
        let y0 = gy + 1;
        assert_eq!(w.get_block(wx, y0, wz), OAK_PLANKS, "mansion ground floor exists");
        let mut chests = 0;
        let mut shelves = 0;
        let mut furnaces = 0;
        for z in (wz - 4)..=(wz + 4) {
            for x in (wx - 6)..=(wx + 6) {
                for y in y0..=(y0 + 8) {
                    match w.get_block(x, y, z) {
                        CHEST => chests += 1,
                        BOOKSHELF => shelves += 1,
                        FURNACE => furnaces += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(chests >= 8, "mansion chests on both floors, got {}", chests);
        assert!(shelves >= 3, "mansion bookshelves, got {}", shelves);
        assert_eq!(furnaces, 1, "mansion furnace");

        // --- ruins ---
        let mut ruin = None;
        'ruin_scan: for seed in [1u32, 42, 777, 31337, 20261214] {
            let w = World::new(seed);
            for gz in -3..=3 {
                for gx in -3..=3 {
                    if let Some(site) = w.ruin_site(gx, gz) {
                        ruin = Some((seed, site));
                        break 'ruin_scan;
                    }
                }
            }
        }
        let (seed, (wx, wz, gy)) = ruin.expect("no ruin site found");
        let mut w = World::new(seed);
        for dz in -1..=1 {
            for dx in -1..=1 {
                w.ensure_chunk((wx >> 4) + dx, (wz >> 4) + dz);
            }
        }
        assert_eq!(w.get_block(wx, gy + 1, wz), CHEST, "ruin treasure chest");
        let mut stone = 0;
        for z in (wz - 2)..=(wz + 2) {
            for x in (wx - 2)..=(wx + 2) {
                for y in gy..=(gy + 4) {
                    if matches!(w.get_block(x, y, z), COBBLE | STONE_BRICKS | MOSSY_COBBLE) {
                        stone += 1;
                    }
                }
            }
        }
        assert!(stone > 10, "ruin masonry expected, got {}", stone);
    }


    #[test]
    fn rivers_and_lakes_are_carved_inland() {
        let mut river_col: Option<(i32, i32, i32)> = None;
        let mut lake_col: Option<(i32, i32, i32)> = None;
        let mut river_bad_biome = 0;
        for seed in [42u32, 1, 777, 20261214, 31337] {
            let w = World::new(seed);
            for z in (-1600..=1600).step_by(8) {
                for x in (-1600..=1600).step_by(8) {
                    let c = w.column_info(x, z);
                    if matches!(c.biome, Biome::Ocean | Biome::Beach) || c.height >= SEA_LEVEL {
                        continue;
                    }
                    let rs = w.river_strength(x, z);
                    if rs > 0.5 {
                        if matches!(c.biome, Biome::Badlands | Biome::Mountains | Biome::Swamp) {
                            river_bad_biome += 1;
                        }
                        if river_col.is_none() {
                            river_col = Some((seed as i32, x, z));
                        }
                    } else if rs < 0.2 && lake_col.is_none() {
                        lake_col = Some((seed as i32, x, z));
                    }
                    if river_col.is_some() && lake_col.is_some() {
                        break;
                    }
                }
                if river_col.is_some() && lake_col.is_some() {
                    break;
                }
            }
            if river_col.is_some() && lake_col.is_some() {
                break;
            }
        }
        let (seed, rx, rz) = river_col.expect("expected a river corridor below sea level inland");
        let (lseed, lx, lz) = lake_col.expect("expected an inland lake basin");
        assert_eq!(river_bad_biome, 0, "rivers must not carve through badlands/mountains/swamp");

        // determinism of river strength and column info
        let w = World::new(seed as u32);
        assert_eq!(w.river_strength(rx, rz), w.river_strength(rx, rz));
        let c1 = w.column_info(rx, rz);
        assert_eq!(c1.height, w.column_info(rx, rz).height);

        // generated river chunk: water at sea level with a solid gravel/sand bed below
        let mut w = World::new(seed as u32);
        w.ensure_chunk(rx >> 4, rz >> 4);
        let col = w.column_info(rx, rz);
        assert!(col.height < SEA_LEVEL, "river bed is below sea level: {}", col.height);
        assert_eq!(w.get_block(rx, SEA_LEVEL, rz), WATER, "river is filled with water up to sea level");
        let bed = w.get_block(rx, col.height, rz);
        assert!(matches!(bed, SAND | GRAVEL | DIRT | GRASS | STONE | PODZOL), "river bed is solid, got {}", bed);
        assert!(matches!(bed, SAND | GRAVEL), "river column picked as a river should have a gravel/sand bed, got {}", bed);

        // lake chunk: also flooded at sea level
        let mut lw = World::new(lseed as u32);
        lw.ensure_chunk(lx >> 4, lz >> 4);
        let lcol = lw.column_info(lx, lz);
        assert!(lcol.height < SEA_LEVEL, "lake bed below sea level: {}", lcol.height);
        assert_eq!(lw.get_block(lx, SEA_LEVEL, lz), WATER, "lake holds water at sea level");
    }


    #[test]
    fn richer_caves_geodes_shafts_lakes_and_lava_falls() {
        // --- crystal geode ---
        let mut geode = None;
        'g: for seed in [42u32, 1, 777, 20261214, 31337] {
            let w = World::new(seed);
            for gz in -3..=3 {
                for gx in -3..=3 {
                    if let Some(site) = w.geode_site(gx, gz) {
                        geode = Some((seed, site));
                        break 'g;
                    }
                }
            }
        }
        let (seed, (gx, gz, cy, r)) = geode.expect("no geode site found");
        let mut gw = World::new(seed);
        let (cx, cz) = (gx >> 4, gz >> 4);
        for dz in -1..=1 {
            for dx in -1..=1 {
                gw.ensure_chunk(cx + dx, cz + dz);
            }
        }
        let mut shell = 0;
        let mut amethyst = 0;
        for y in (cy - 7)..=(cy + 7) {
            for z in (gz - 7)..=(gz + 7) {
                for x in (gx - 7)..=(gx + 7) {
                    match gw.get_block(x, y, z) {
                        GEODE_SHELL => shell += 1,
                        AMETHYST_BLOCK => amethyst += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(shell > 30, "geode shell expected, got {} blocks", shell);
        assert!(amethyst > 15, "amethyst lining expected, got {} blocks", amethyst);
        let _ = r;

        // --- vertical ore shaft ---
        let mut shaft = None;
        's: for seed in [42u32, 1, 777, 20261214, 31337, 99, 123, 2024] {
            let w = World::new(seed);
            for gz in -2..=2 {
                for gx in -2..=2 {
                    if let Some(site) = w.shaft_site(gx, gz) {
                        shaft = Some((seed, site));
                        break 's;
                    }
                }
            }
        }
        let (seed, (sx, sz)) = shaft.expect("no shaft site found");
        let mut sw = World::new(seed);
        for dz in -1..=1 {
            for dx in -1..=1 {
                sw.ensure_chunk((sx >> 4) + dx, (sz >> 4) + dz);
            }
        }
        let col = sw.column_info(sx, sz);
        // the 3x3 tube is carved from the near-surface down to y=12
        let mut carved = 0;
        for y in 14..=(col.height - 4) {
            if sw.get_block(sx, y, sz) == AIR && sw.get_block(sx + 1, y, sz) == AIR {
                carved += 1;
            }
        }
        assert!(carved > 10, "shaft should be an open 3x3 tube, carved {} levels", carved);
        let mut ring_ores = 0;
        for y in 12..=(col.height - 3) {
            for dz in -2..=2i32 {
                for dx in -2..=2i32 {
                    if dx.abs() != 2 && dz.abs() != 2 {
                        continue;
                    }
                    if matches!(sw.get_block(sx + dx, y, sz + dz), COAL_ORE | IRON_ORE | GOLD_ORE | DIAMOND_ORE) {
                        ring_ores += 1;
                    }
                }
            }
        }
        assert!(ring_ores > 5, "ore specks expected around the shaft, got {}", ring_ores);

        // --- underground lakes ---
        let mut underground_water = 0;
        for seed in [42u32, 1, 777, 20261214, 31337] {
            let mut w = World::new(seed);
            for cz in 0..4 {
                for cx in 0..4 {
                    w.ensure_chunk(cx, cz);
                }
            }
            for (&(cx, cz), ch) in &w.chunks {
                if w.column_info(cx * 16 + 8, cz * 16 + 8).height <= SEA_LEVEL + 4 {
                    continue;
                }
                for y in 6..=14usize {
                    for lz in 0..16 {
                        for lx in 0..16 {
                            if ch.blocks[chunk_idx(lx, y, lz)] == WATER {
                                underground_water += 1;
                            }
                        }
                    }
                }
            }
            if underground_water > 0 {
                break;
            }
        }
        assert!(underground_water > 5, "expected underground lakes in deep cave cells, got {}", underground_water);

        // --- lava falls ---
        let mut found_fall = false;
        'f: for seed in [42u32, 1, 777, 20261214, 31337, 99, 123, 2024, 5, 13] {
            let w = World::new(seed);
            for gz in -3..=3i32 {
                for gx in -3..=3i32 {
                    let Some((wx, wz)) = w.lava_fall_site(gx, gz) else { continue };
                    let mut fw = World::new(seed);
                    fw.ensure_chunk(wx >> 4, wz >> 4);
                    let mut src = false;
                    let mut falling = 0;
                    for y in 7..=60 {
                        match fw.get_block(wx, y, wz) {
                            LAVA => src = true,
                            LAVA_FALLING => falling += 1,
                            _ => {}
                        }
                    }
                    if src && falling > 0 {
                        found_fall = true;
                        break 'f;
                    }
                }
            }
        }
        assert!(found_fall, "expected a lava fall inside a cave ceiling pocket");
    }


    #[test]
    fn save_slots_and_peek_save_metadata() {
        use crate::player::{GameMode, Player, PlayerSave};
        assert_eq!(slot_path(0), "world.mcr");
        assert_eq!(slot_path(1), "world_2.mcr");
        assert_eq!(slot_path(4), "world_5.mcr");
        assert_eq!(SAVE_SLOTS, 5);
        assert!(peek_save("/nonexistent/never/slot.mcr").is_none());

        let (mut w, py) = water_arena();
        w.time = 1234.5;
        let mut p = Player::new(Vec3::new(11.5, py as f32 + 2.0, 12.5));
        p.health = 14.0;
        p.mode = GameMode::Creative;
        let ps = PlayerSave::from_player(&p);
        let path_buf = std::env::temp_dir().join(format!("mcr_peek_{}.mcr", std::process::id()));
        let path = path_buf.to_str().unwrap().to_string();
        let nether = World::new_with_dimension(w.seed, Dimension::Nether);
        w.save_with_nether(&path, &ps, &[], Some(&nether)).expect("save");
        let m = peek_save(&path).expect("peek");
        assert_eq!(m.seed, w.seed);
        assert_eq!(m.dimension, Dimension::Overworld);
        assert!((m.time - 1234.5).abs() < 1e-6);
        assert!((m.health - 14.0).abs() < 1e-4);
        assert!((m.pos - p.pos).length() < 1e-4);
        assert!(m.size > 1000);
        // legacy MCR3 header: magic, seed, time, spawn(3), edit_count, edits, pos..., health
        let mut legacy: Vec<u8> = Vec::new();
        legacy.extend_from_slice(b"MCR3");
        legacy.extend_from_slice(&555u32.to_le_bytes());
        legacy.extend_from_slice(&99.0f64.to_le_bytes());
        for v in [1.0f32, 70.0, 2.0] {
            legacy.extend_from_slice(&v.to_le_bytes());
        }
        legacy.extend_from_slice(&0u32.to_le_bytes());
        for v in [4.0f32, 72.0, 6.0, 0.5, -0.2, 17.0] {
            legacy.extend_from_slice(&v.to_le_bytes());
        }
        let lp = std::env::temp_dir().join(format!("mcr_peek_legacy_{}.mcr", std::process::id()));
        std::fs::write(&lp, &legacy).unwrap();
        let lm = peek_save(lp.to_str().unwrap()).expect("legacy peek");
        assert_eq!(lm.seed, 555);
        assert_eq!(lm.dimension, Dimension::Overworld);
        assert!((lm.time - 99.0).abs() < 1e-6);
        assert!((lm.health - 17.0).abs() < 1e-4);
        assert!((lm.pos.x - 4.0).abs() < 1e-4);
        let _ = std::fs::remove_file(&lp);
        let _ = std::fs::remove_file(&path);
    }


    #[test]
    fn biome_villages_ocean_monument_and_river_bridges_generate() {
        use crate::atlas::t;
        // ---- villages in taiga/snowy and desert ----
        for (want, seed_hint) in [
            (Biome::Taiga, 20261214u32),
            (Biome::Snowy, 20261214u32),
            (Biome::Desert, 20261214u32),
        ] {
            let mut found = None;
            'search: for seed in [seed_hint, 42, 7, 1, 99, 31337, 555, 1234, 2024, 77, 31415, 2026, 8888] {
                let w = World::new(seed);
                for rz in -9..=9 {
                    for rx in -9..=9 {
                        if let Some((vx, vz, _)) = w.village_site(rx, rz) {
                            if w.column_info(vx, vz).biome == want {
                                found = Some((seed, vx, vz));
                                break 'search;
                            }
                        }
                    }
                }
            }
            let (seed, vx, vz) = found.unwrap_or_else(|| panic!("no {:?} village site found", want));
            let mut w = World::new(seed);
            let (ccx, ccz) = (vx >> 4, vz >> 4);
            for dz in -2..=2 {
                for dx in -2..=2 {
                    w.ensure_chunk(ccx + dx, ccz + dz);
                }
            }
            let mut chests = 0;
            let mut sandstone = 0;
            let mut planks = 0;
            let mut cobble = 0;
            for dz in -20..=20 {
                for dx in -20..=20 {
                    for y in (SEA_LEVEL..WORLD_HEIGHT as i32 - 4).rev() {
                        match w.get_block(vx + dx, y, vz + dz) {
                            CHEST => {
                                chests += 1;
                                break;
                            }
                            SANDSTONE => sandstone += 1,
                            OAK_PLANKS => planks += 1,
                            COBBLE => cobble += 1,
                            _ => {}
                        }
                    }
                }
            }
            assert!(chests >= 5, "{:?} village should keep 5 chests, got {}", want, chests);
            match want {
                Biome::Desert => {
                    assert!(sandstone >= 120, "desert village walls/roofs should be sandstone, got {}", sandstone);
                    assert!(planks < sandstone, "desert village should not be mostly planks");
                }
                _ => {
                    assert!(planks >= 80, "{:?} village walls should be planks, got {}", want, planks);
                    assert!(cobble >= 60, "{:?} village should have cobble roof/foundation, got {}", want, cobble);
                }
            }
        }

        // ---- ocean monument ----
        let mut mon = None;
        'msearch: for seed in [42u32, 1, 777, 20261214, 31337, 99, 123, 2024, 7, 555, 1234, 77, 31415] {
            let w = World::new(seed);
            for gz in -3..=3 {
                for gx in -3..=3 {
                    if let Some((mx, mz)) = w.monument_site(gx, gz) {
                        mon = Some((seed, mx, mz));
                        break 'msearch;
                    }
                }
            }
        }
        let (seed, mx, mz) = mon.expect("no ocean monument site found");
        let mut w = World::new(seed);
        let (mcx, mcz) = (mx >> 4, mz >> 4);
        for dz in -1..=1 {
            for dx in -1..=1 {
                w.ensure_chunk(mcx + dx, mcz + dz);
            }
        }
        let (mut prism, mut lanterns, mut chests, mut gold, mut air_room) = (0, 0, 0, 0, 0);
        for y in (SEA_LEVEL - 20)..=(SEA_LEVEL + 2) {
            for dz in -8..=8i32 {
                for dx in -8..=8i32 {
                    match w.get_block(mx + dx, y, mz + dz) {
                        PRISMARINE => prism += 1,
                        SEA_LANTERN => lanterns += 1,
                        CHEST => chests += 1,
                        GOLD_BLOCK => gold += 1,
                        AIR if dx >= -5 && dx <= 5 && dz >= -5 && dz <= 5 => air_room += 1,
                        _ => {}
                    }
                }
            }
        }
        assert!(prism > 250, "monument should be built of prismarine, got {}", prism);
        assert!(lanterns >= 4, "monument should be lit with sea lanterns, got {}", lanterns);
        assert_eq!(gold, 1, "monument treasure room has one gold block");
        assert_eq!(chests, 2, "monument treasure room has two chests");
        assert!(air_room > 100, "monument treasure room should be hollow, got {} air", air_room);
        // the whole monument stays underwater
        for y in SEA_LEVEL..(SEA_LEVEL + 4) {
            for dz in -8..=8i32 {
                for dx in -8..=8i32 {
                    assert!(
                        !matches!(w.get_block(mx + dx, y, mz + dz), PRISMARINE | SEA_LANTERN),
                        "monument pokes above the sea surface at y={}",
                        y
                    );
                }
            }
        }
        let _ = t::PRISMARINE;

        // ---- river bridge ----
        let mut br = None;
        'bsearch: for seed in [20261214u32, 42, 7, 1, 99, 31337, 555, 1234, 2024, 77, 31415, 2026, 8888, 55555] {
            let w = World::new(seed);
            for gz in -5..=5 {
                for gx in -5..=5 {
                    if let Some((bx, bz)) = w.bridge_site(gx, gz) {
                        if let Some((lx, rx, dy)) = w.bridge_span(bx, bz) {
                            br = Some((seed, bx, bz, lx, rx, dy));
                            break 'bsearch;
                        }
                    }
                }
            }
        }
        let (seed, bx, bz, lx, rx, dy) = br.expect("no river bridge site found");
        let mut w = World::new(seed);
        for cz in ((bz - 6) >> 4)..=((bz + 6) >> 4) {
            for cx in ((lx - 1) >> 4)..=((rx + 1) >> 4) {
                w.ensure_chunk(cx, cz);
            }
        }
        for x in lx..=rx {
            for z in (bz - 2)..=(bz + 2) {
                assert_eq!(
                    w.get_block(x, dy, z),
                    OAK_PLANKS,
                    "bridge deck missing at ({},{},{})",
                    x,
                    dy,
                    z
                );
            }
            for z in [bz - 2, bz + 2] {
                assert!(matches!(w.get_block(x, dy + 1, z), OAK_PLANKS | OAK_LOG), "railing missing at x={}", x);
                assert_eq!(w.get_block(x, dy + 1, bz), AIR, "walkway should be clear at x={}", x);
            }
        }
        let mut pillars = 0;
        for x in lx..=rx {
            for z in [bz - 2, bz + 2] {
                let g = w.column_info(x, z).height;
                if g <= SEA_LEVEL && w.get_block(x, dy - 1, z) == OAK_LOG {
                    pillars += 1;
                }
            }
        }
        assert!(pillars > 0, "bridge should have log pillars into the riverbed");
    }


    #[test]
    fn canyons_plateaus_peaks_islands_reefs_trenches_and_arches_generate() {
        let seeds = [42u32, 1, 777, 20261214, 31337];
        let mut canyon: Option<(u32, i32, i32, i32)> = None;
        let mut plateau: Option<(u32, i32, i32)> = None;
        let mut peak: Option<(u32, i32, i32, i32)> = None;
        let mut island: Option<(u32, i32, i32)> = None;
        let mut reef: Option<(u32, i32, i32)> = None;
        let mut trench: Option<(u32, i32, i32)> = None;
        'scan: for &seed in &seeds {
            let w = World::new(seed);
            for z in (-1400..=1400).step_by(28) {
                for x in (-1400..=1400).step_by(28) {
                    let c = w.column_info(x, z);
                    if canyon.is_none() && c.canyon > 0.75 && c.height > SEA_LEVEL + 2 {
                        // require a tall canyon wall nearby outside the corridor
                        let mut wall = false;
                        for (dx, dz) in [(24, 0), (-24, 0), (0, 24), (0, -24), (18, 18), (-18, 18), (18, -18), (-18, -18)] {
                            let c2 = w.column_info(x + dx, z + dz);
                            if c2.canyon == 0.0 && c2.height > c.height + 7 {
                                wall = true;
                                break;
                            }
                        }
                        if wall {
                            canyon = Some((seed, x, z, c.height));
                        }
                    }
                    if plateau.is_none() && c.plateau > 0.8 && c.height > SEA_LEVEL + 4 {
                        let c2 = w.column_info(x + 3, z);
                        if c2.plateau > 0.6 && (c2.height - c.height).abs() <= 1 {
                            plateau = Some((seed, x, z));
                        }
                    }
                    if peak.is_none() && c.biome == Biome::Mountains && c.height > 104 {
                        peak = Some((seed, x, z, c.height));
                    }
                    if island.is_none() && c.island && c.height > SEA_LEVEL + 2 {
                        island = Some((seed, x, z));
                    }
                    if reef.is_none() && c.ocean == OceanFeature::Reef && c.biome == Biome::Ocean && c.height >= SEA_LEVEL - 7 && c.height <= SEA_LEVEL {
                        reef = Some((seed, x, z));
                    }
                    if trench.is_none() && c.ocean == OceanFeature::Trench && c.biome == Biome::Ocean && c.height <= SEA_LEVEL - 12 {
                        trench = Some((seed, x, z));
                    }
                    if canyon.is_some() && plateau.is_some() && peak.is_some() && island.is_some() && reef.is_some() && trench.is_some() {
                        break 'scan;
                    }
                }
            }
        }
        assert!(canyon.is_some(), "no terraced canyon with tall walls found");
        assert!(plateau.is_some(), "no terraced plateau found");
        assert!(peak.is_some(), "no high mountain peak above the snow line found");
        assert!(island.is_some(), "no ocean island found");
        assert!(reef.is_some(), "no shallow reef shelf found");
        assert!(trench.is_some(), "no deep ocean trench found");

        // ---- canyon: determinism, layered rock floor and depth ----
        let (seed, cx, cz, ch) = canyon.unwrap();
        let w = World::new(seed);
        let cs = w.canyon_strength(cx, cz);
        assert_eq!(cs, w.canyon_strength(cx, cz), "canyon strength must be deterministic");
        assert!(cs > 0.75);
        let mut w = World::new(seed);
        w.ensure_chunk(cx >> 4, cz >> 4);
        let top = w.get_block(cx, ch, cz);
        assert!(
            matches!(top, STONE | SANDSTONE | GRAVEL | TERRA_ORANGE | TERRA_RED),
            "canyon wall/floor should use layered rock strata, got {} ({})",
            top,
            def(top).name
        );
        assert!(ch >= SEA_LEVEL + 3, "canyon floor stays dry above sea level");

        // ---- plateau: flat terraced top ----
        let (pseed, px, pz) = plateau.unwrap();
        let mut pw = World::new(pseed);
        let pc = pw.column_info(px, pz);
        let pn = pw.column_info(px + 3, pz);
        assert!(pc.plateau > 0.8 && pn.plateau > 0.6);
        assert!((pc.height - pn.height).abs() <= 1, "plateau top should be flat/terraced");
        pw.ensure_chunk(px >> 4, pz >> 4);
        assert!(pw.get_block(px, pc.height, pz) != AIR);

        // ---- mountain peak: snow cap blocks ----
        let (mseed, mx, mz, mh) = peak.unwrap();
        let mut mw = World::new(mseed);
        let mc = mw.column_info(mx, mz);
        assert_eq!(mc.biome, Biome::Mountains);
        assert!(mc.height > 104);
        mw.ensure_chunk(mx >> 4, mz >> 4);
        let mtop = mw.get_block(mx, mc.height, mz);
        assert!(matches!(mtop, SNOW | ICE | STONE), "mountain peak top should be snow/rock, got {} ({})", mtop, def(mtop).name);
        let _ = mh;

        // ---- island: land above the sea in open ocean ----
        let (iseed, ix, iz) = island.unwrap();
        let mut iw = World::new(iseed);
        let ic = iw.column_info(ix, iz);
        assert!(ic.island && ic.height > SEA_LEVEL + 1);
        let ocean_around = [(32i32, 0i32), (-32, 0), (0, 32), (0, -32)]
            .iter()
            .filter(|(dx, dz)| iw.column_info(ix + dx, iz + dz).biome == Biome::Ocean)
            .count();
        assert!(ocean_around >= 2, "island should sit in open ocean (ocean neighbours {})", ocean_around);
        iw.ensure_chunk(ix >> 4, iz >> 4);
        let ib = iw.get_block(ix, ic.height, iz);
        assert!(ib != AIR && !matches!(ib, WATER | FLOW1 | FLOW2 | FLOW3 | FLOW4 | FLOW5 | FLOW6 | FLOW7 | FALLING_WATER));

        // ---- reef: shallow water over sand/gravel ----
        let (rseed, rx, rz) = reef.unwrap();
        let mut rw = World::new(rseed);
        let rc = rw.column_info(rx, rz);
        rw.ensure_chunk(rx >> 4, rz >> 4);
        assert_eq!(rw.get_block(rx, SEA_LEVEL, rz), WATER, "reef is under water");
        let rbed = rw.get_block(rx, rc.height, rz);
        assert!(matches!(rbed, SAND | GRAVEL), "reef bed should be sand/gravel, got {}", rbed);

        // ---- trench: deep water over gravel ----
        let (tseed, tx, tz) = trench.unwrap();
        let mut tw = World::new(tseed);
        let tc = tw.column_info(tx, tz);
        tw.ensure_chunk(tx >> 4, tz >> 4);
        assert_eq!(tw.get_block(tx, SEA_LEVEL, tz), WATER, "trench is under water");
        assert!(tc.height <= SEA_LEVEL - 12, "trench should be deep (height {})", tc.height);
        assert!(matches!(tw.get_block(tx, tc.height, tz), GRAVEL | STONE | SAND));

        // ---- rock arch site ----
        let mut arch = None;
        'arch: for &seed in &seeds {
            let w = World::new(seed);
            for gz in -8..=8 {
                for gx in -8..=8 {
                    if let Some(site) = w.rock_arch_site(gx, gz) {
                        arch = Some((seed, site));
                        break 'arch;
                    }
                }
            }
        }
        let (aseed, (ax, az, orient, _)) = arch.expect("no rock arch site found");
        let mut aw = World::new(aseed);
        for dz in -1..=1 {
            for dx in -1..=1 {
                aw.ensure_chunk((ax >> 4) + dx, (az >> 4) + dz);
            }
        }
        let mut gy = SEA_LEVEL;
        for step in -7..=7i32 {
            for d in -2..=2i32 {
                let (x, z) = if orient == 0 { (ax + step, az + d) } else { (ax + d, az + step) };
                gy = gy.max(aw.column_info(x, z).height);
            }
        }
        let is_arch_mat = |b: u8| matches!(b, STONE | SANDSTONE | COBBLE | MOSSY_COBBLE | TERRA_ORANGE | TERRA_RED | SNOW | SAND);
        // top of the arch at its centre and its opening below are as expected
        let (cx2, cz2) = (ax, az);
        let ctop = aw.get_block(cx2, gy + 12, cz2);
        assert!(is_arch_mat(ctop), "arch crown should be rock at y={}, got {} ({})", gy + 12, ctop, def(ctop).name);
        let copen = aw.get_block(cx2, gy + 5, cz2);
        assert!(!is_arch_mat(copen), "under the arch should be an open passage, got {} ({})", copen, def(copen).name);
        // the legs are solid rock and the span has plenty of arch blocks above the ground
        let (ex, ez) = if orient == 0 { (ax + 6, az) } else { (ax, az + 6) };
        assert!(is_arch_mat(aw.get_block(ex, gy + 4, ez)), "arch leg should be solid rock");
        let mut arch_blocks = 0;
        for y in (gy + 4)..=(gy + 14) {
            for step in -6..=6i32 {
                for d in -1..=1i32 {
                    let (x, z) = if orient == 0 { (ax + step, az + d) } else { (ax + d, az + step) };
                    if is_arch_mat(aw.get_block(x, y, z)) {
                        arch_blocks += 1;
                    }
                }
            }
        }
        assert!(arch_blocks > 60, "rock arch should have a solid span, got {} blocks", arch_blocks);
        assert_eq!(w.canyon_strength(cx, cz), w.canyon_strength(cx, cz));
    }


    #[test]
    fn ravines_lava_tubes_underground_biomes_and_rivers_generate() {
        use crate::block::{is_solid, LAVA, WATER};
        let seeds = [42u32, 1, 777, 20261214, 31337, 99, 123, 2024];

        // ---- ravine with a bottom lava stream and a natural rock bridge ----
        let mut ravine = None;
        let mut bridge_col = None;
        'rave: for &seed in &seeds {
            let w = World::new(seed);
            for z in (-1200..=1200).step_by(20) {
                for x in (-1200..=1200).step_by(20) {
                    let c = w.column_info(x, z);
                    if ravine.is_none() && c.ravine > 0.75 && c.height < 44 && c.height > 4 {
                        let mut wall = false;
                        for (dx, dz) in [(20, 0), (-20, 0), (0, 20), (0, -20)] {
                            let c2 = w.column_info(x + dx, z + dz);
                            if c2.ravine == 0.0 && c2.height > c.height + 15 {
                                wall = true;
                                break;
                            }
                        }
                        if wall {
                            ravine = Some((seed, x, z));
                        }
                    }
                    if bridge_col.is_none() && c.ravine > 0.45 && w.ravine_bridge_at(x, z) {
                        bridge_col = Some((seed, x, z));
                    }
                    if ravine.is_some() && bridge_col.is_some() {
                        break 'rave;
                    }
                }
            }
        }
        let (rseed, rx, rz) = ravine.expect("no deep ravine with lava-bottom column found");
        let mut rw = World::new(rseed);
        rw.ensure_chunk(rx >> 4, rz >> 4);
        let rc = rw.column_info(rx, rz);
        assert!(rc.ravine > 0.75 && rc.height < 44);
        let floor = rw.get_block(rx, rc.height, rz);
        assert!(
            matches!(floor, STONE | SANDSTONE | GRAVEL | TERRA_ORANGE | TERRA_RED | COAL_ORE | IRON_ORE | GOLD_ORE | DIAMOND_ORE | REDSTONE_ORE),
            "ravine bottom should be layered rock, got {} ({})",
            floor,
            def(floor).name
        );
        assert_eq!(rw.get_block(rx, rc.height + 1, rz), LAVA, "ravine bottom should hold a lava stream");
        assert!(rw.get_block(rx, rc.height + 5, rz) == AIR || is_plant(rw.get_block(rx, rc.height + 5, rz)), "ravine shaft should be open above the lava");

        let (bseed, bx, bz) = bridge_col.expect("no ravine bridge column found");
        let mut bw = World::new(bseed);
        bw.ensure_chunk(bx >> 4, bz >> 4);
        let bc = bw.column_info(bx, bz);
        let deck = bw.get_block(bx, bc.height + 8, bz);
        assert!(
            matches!(deck, STONE | SANDSTONE | GRAVEL | TERRA_ORANGE | TERRA_RED | COAL_ORE | IRON_ORE | GOLD_ORE | DIAMOND_ORE | REDSTONE_ORE),
            "rock bridge deck should be stone-like at floor+8, got {} ({})",
            deck,
            def(deck).name
        );
        assert_eq!(bw.get_block(bx, bc.height + 4, bz), AIR, "there should be open space below the rock bridge");

        // ---- lava tubes: carved air passage and pooled lava at the bottom ----
        let mut tube_air = 0;
        let mut tube_lava = 0;
        'tube: for &seed in &seeds {
            let w0 = World::new(seed);
            let mut base = None;
            'findland: for z in (-240..=240).step_by(16) {
                for x in (-240..=240).step_by(16) {
                    let c = w0.column_info(x, z);
                    if c.height > SEA_LEVEL + 14 && !matches!(c.biome, Biome::Ocean | Biome::Beach) {
                        base = Some((x, z));
                        break 'findland;
                    }
                }
            }
            let Some((fx, fz)) = base else { continue };
            let mut w = World::new(seed);
            let (c0x, c0z) = (fx >> 4, fz >> 4);
            for dz in -2..=2 {
                for dx in -2..=2 {
                    w.ensure_chunk(c0x + dx, c0z + dz);
                }
            }
            for (&(cx, cz), ch) in &w.chunks {
                for y in 6..=36usize {
                    for lz in 0..CHUNK_SIZE {
                        for lx in 0..CHUNK_SIZE {
                            let wx = cx * 16 + lx as i32;
                            let wz = cz * 16 + lz as i32;
                            if !w.lava_tube_at(wx, y as i32, wz) {
                                continue;
                            }
                            let b = ch.blocks[chunk_idx(lx, y, lz)];
                            if y >= 14 && b == AIR {
                                tube_air += 1;
                            }
                            if y <= 12 && b == LAVA {
                                tube_lava += 1;
                            }
                        }
                    }
                }
            }
            if tube_air > 20 && tube_lava > 5 {
                break 'tube;
            }
        }
        assert!(tube_air > 20, "lava tube network should carve open tunnels (found {} air cells)", tube_air);
        assert!(tube_lava > 5, "lava tubes should pool lava at the bottom (found {} lava cells)", tube_lava);

        // ---- underground biomes: crystal caves and mushroom grottoes ----
        let mut crystal = None;
        let mut mushroom = None;
        'biomes: for &seed in &seeds {
            let w = World::new(seed);
            for z in (-1200..=1200).step_by(24) {
                for x in (-1200..=1200).step_by(24) {
                    let c = w.column_info(x, z);
                    if c.height <= SEA_LEVEL + 10 || matches!(c.biome, Biome::Ocean | Biome::Beach) {
                        continue;
                    }
                    let zone = w.cave_biome_at(x, 20, z);
                    if zone == 1 && crystal.is_none() {
                        crystal = Some((seed, x, z));
                    }
                    if zone == 2 && mushroom.is_none() {
                        mushroom = Some((seed, x, z));
                    }
                    if crystal.is_some() && mushroom.is_some() {
                        break 'biomes;
                    }
                }
            }
        }
        let (cseed, cx0, cz0) = crystal.expect("no crystal cave zone found");
        let mut cw = World::new(cseed);
        let (ccx, ccz) = (cx0 >> 4, cz0 >> 4);
        for dz in -2..=2 {
            for dx in -2..=2 {
                cw.ensure_chunk(ccx + dx, ccz + dz);
            }
        }
        let mut crystal_blocks = 0;
        for (&(cx, cz), ch) in &cw.chunks {
            for y in 8..=44usize {
                for lz in 0..CHUNK_SIZE {
                    for lx in 0..CHUNK_SIZE {
                        let wx = cx * 16 + lx as i32;
                        let wz = cz * 16 + lz as i32;
                        if cw.cave_biome_at(wx, y as i32, wz) == 1 && ch.blocks[chunk_idx(lx, y, lz)] == AMETHYST_BLOCK {
                            crystal_blocks += 1;
                        }
                    }
                }
            }
        }
        assert!(crystal_blocks > 0, "crystal caves should grow amethyst blocks (found {})", crystal_blocks);

        let (mseed, mx0, mz0) = mushroom.expect("no mushroom grotto zone found");
        let mut mw = World::new(mseed);
        let (mcx, mcz) = (mx0 >> 4, mz0 >> 4);
        for dz in -2..=2 {
            for dx in -2..=2 {
                mw.ensure_chunk(mcx + dx, mcz + dz);
            }
        }
        let mut shrooms = 0;
        for (&(cx, cz), ch) in &mw.chunks {
            for y in 8..=44usize {
                for lz in 0..CHUNK_SIZE {
                    for lx in 0..CHUNK_SIZE {
                        let wx = cx * 16 + lx as i32;
                        let wz = cz * 16 + lz as i32;
                        let b = ch.blocks[chunk_idx(lx, y, lz)];
                        if (b == GLOW_MUSHROOM || b == CAVE_MUSHROOM) && mw.cave_biome_at(wx, y as i32, wz) == 2 {
                            shrooms += 1;
                        }
                    }
                }
            }
        }
        assert!(shrooms > 0, "mushroom grottoes should grow glowing/cave mushrooms (found {})", shrooms);

        // ---- underground river channel with water at the bottom and air above ----
        let mut river = None;
        'riv: for &seed in &seeds {
            let w = World::new(seed);
            for z in (-1200..=1200).step_by(24) {
                for x in (-1200..=1200).step_by(24) {
                    let c = w.column_info(x, z);
                    if c.height > SEA_LEVEL + 16
                        && !matches!(c.biome, Biome::Ocean | Biome::Beach)
                        && c.canyon < 0.1
                        && c.ravine < 0.2
                    {
                        let urs = w.underground_river_strength(x, z);
                        if urs > 0.65 {
                            river = Some((seed, x, z, urs));
                            break 'riv;
                        }
                    }
                }
            }
        }
        let (rwseed, wx, wz, urs) = river.expect("no underground river column found");
        let mut riverw = World::new(rwseed);
        riverw.ensure_chunk(wx >> 4, wz >> 4);
        let h = riverw.column_info(wx, wz).height;
        let core = smoothstep(0.15, 0.75, urs);
        let half = (2.0 + core * 2.5).round() as i32;
        let ylo = (21 - half).max(4);
        let yhi = (21 + half).min(h - 5).min(WORLD_HEIGHT as i32 - 8);
        assert!(yhi > ylo + 2, "river channel should fit below the surface");
        assert_eq!(riverw.get_block(wx, ylo, wz), WATER, "underground river should hold water at its bed");
        assert_eq!(riverw.get_block(wx, 21, wz), AIR, "underground river should have an air tunnel above the water");
    }


    #[test]
    fn badlands_transitions_through_dry_biomes_without_green_gap() {
        let seeds = [42u32, 1, 777, 20261214, 31337, 99, 123, 2024, 555];
        let mut checked = 0;
        let mut dry_border = 0;
        let mut edge_sample = None;
        for &seed in &seeds {
            let w = World::new(seed);
            let mut centre = None;
            'find: for z in (-2500..=2500).step_by(24) {
                for x in (-2500..=2500).step_by(24) {
                    if w.column_info(x, z).biome == Biome::Badlands {
                        centre = Some((x, z));
                        break 'find;
                    }
                }
            }
            let Some((cx, cz)) = centre else { continue };
            for z in (cz - 90)..=(cz + 90) {
                for x in (cx - 90)..=(cx + 90) {
                    let a = w.column_info(x, z);
                    if a.biome == Biome::Badlands && edge_sample.is_none() && a.blend > 0.02 && a.blend < 0.6 {
                        edge_sample = Some((seed, x, z));
                    }
                    for (dx, dz) in [(1, 0), (0, 1)] {
                        let b = w.column_info(x + dx, z + dz);
                        if a.ravine > 0.05 || b.ravine > 0.05 || a.canyon > 0.05 || b.canyon > 0.05 {
                            continue;
                        }
                        if a.biome == b.biome {
                            continue;
                        }
                        let bad_first = a.biome == Biome::Badlands;
                        let bad_second = b.biome == Biome::Badlands;
                        if !bad_first && !bad_second {
                            continue;
                        }
                        let other = if bad_first { b.biome } else { a.biome };
                        checked += 1;
                        match other {
                            Biome::Desert | Biome::Savanna => dry_border += 1,
                            Biome::Beach | Biome::Ocean | Biome::Mountains => {}
                            _ => panic!(
                                "seed {seed}: badlands directly borders {:?} at ({x},{z})",
                                other
                            ),
                        }
                    }
                }
            }
            if checked > 0 {
                break;
            }
        }
        assert!(checked > 0, "no badlands border found");
        assert!(dry_border > 0, "badlands should transition through desert/savanna (dry borders {dry_border}/{checked})");
        let (eseed, ex, ez) = edge_sample.expect("no badlands edge column sampled");
        let mut ew = World::new(eseed);
        ew.ensure_chunk(ex >> 4, ez >> 4);
        let ec = ew.column_info(ex, ez);
        let top = ew.get_block(ex, ec.height, ez);
        assert!(
            matches!(top, RED_SAND | TERRA_WHITE | TERRA_ORANGE | TERRA_YELLOW | TERRA_RED | TERRA_BROWN | SAND | SANDSTONE),
            "badlands edge surface must stay dry/rocky, got {} ({})",
            top,
            def(top).name
        );
    }


    #[test]
    fn aether_generates_floating_islands_ores_and_return_portal() {
        let mut w = World::new_with_dimension(42, Dimension::Aether);
        for dz in -5..=5 {
            for dx in -5..=5 {
                w.ensure_chunk(dx, dz);
            }
        }
        let top = w.aether_height(0, 0).expect("central island");
        assert_eq!(w.get_block(0, top + 1, 0), AETHER_PORTAL, "return portal at central island");
        assert_eq!(w.get_block(0, top, 0), AETHER_GRASS, "island surface is aether grass");
        let arr = w.aether_arrival();
        assert!(w.aether_height(arr.x.floor() as i32, arr.z.floor() as i32).is_some(), "arrival above island");
        let (mut grass, mut stone, mut ore, mut logs, mut portal) = (0usize, 0usize, 0usize, 0usize, 0usize);
        for ch in w.chunks.values() {
            for &b in ch.blocks.iter() {
                match b {
                    AETHER_GRASS => grass += 1,
                    AETHER_STONE => stone += 1,
                    AETHER_ORE => ore += 1,
                    CHERRY_LOG => logs += 1,
                    AETHER_PORTAL => portal += 1,
                    _ => {}
                }
            }
        }
        assert!(grass > 100, "aether grass on island tops, got {}", grass);
        assert!(stone > 1000, "aether stone island bodies, got {}", stone);
        assert!(ore > 3, "aether ore in islands, got {}", ore);
        assert!(logs > 5, "aether sky trees, got {}", logs);
        assert!(portal >= 1, "return portal present, got {}", portal);
        let mut void_found = false;
        'void: for z in (-220..=220).step_by(8) {
            for x in (-220..=220).step_by(8) {
                if w.aether_height(x, z).is_none() {
                    void_found = true;
                    break 'void;
                }
            }
        }
        assert!(void_found, "open void between floating islands expected");
    }

    #[test]
    fn backpack_survives_save_roundtrip() {
        use crate::items::ItemStack;
        use crate::player::{Player, PlayerSave};
        let (w, py) = water_arena();
        let mut p = Player::new(Vec3::new(4.5, py as f32 + 1.002, 4.5));
        p.backpack[0] = Some(ItemStack::new(crate::items::ITEM_DIAMOND, 3));
        p.backpack[4] = Some(ItemStack::new(crate::items::ITEM_SHIELD, 1));
        p.backpack[8] = Some(ItemStack::new(crate::items::ITEM_COPPER_INGOT, 12));
        let ps = PlayerSave::from_player(&p);
        let path = std::env::temp_dir().join(format!("mcr_backpack_{}.mcr", std::process::id()));
        let path = path.to_str().unwrap().to_string();
        w.save_with_nether(&path, &ps, &[], None).expect("save");
        let (_back, ps_back, _m, _o) = World::load_full(&path).expect("load");
        let _ = std::fs::remove_file(&path);
        let mut q = Player::new(Vec3::ZERO);
        ps_back.apply(&mut q);
        assert_eq!(q.backpack[0].map(|s| (s.id, s.count)), Some((crate::items::ITEM_DIAMOND, 3)));
        assert_eq!(q.backpack[4].map(|s| (s.id, s.dur)), Some((crate::items::ITEM_SHIELD, crate::items::SHIELD_DURABILITY)));
        assert_eq!(q.backpack[8].map(|s| (s.id, s.count)), Some((crate::items::ITEM_COPPER_INGOT, 12)));
        assert!(q.backpack[1].is_none());
    }

}

