// Voxel world: chunks, procedural generation, biome-specific features,
// landmarks, block edits, raycasting and save/load.

use std::collections::HashMap;
use std::fs;
use std::io::Read;

use glam::{IVec3, Vec3};

use crate::block::*;
use crate::noise::{fbm2, fbm3, frand, hash2, hash3, perlin2, perlin3, Rng};

pub const CHUNK_SIZE: usize = 16;
pub const WORLD_HEIGHT: usize = 128;
pub const SEA_LEVEL: i32 = 60;
pub const DAY_LENGTH: f64 = 1200.0; // seconds for a full day/night cycle
pub const SAVE_FILE: &str = "world.mcr";
pub const REGION: i32 = 160; // landmark placement region size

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
        }
    }
}

#[derive(Clone, Copy)]
pub struct ColumnInfo {
    pub height: i32,
    pub biome: Biome,
    pub temp: f32,
    /// 0 outside the badlands, 1 deep inside; drives height blending and surface dithering
    pub blend: f32,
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

pub struct World {
    pub seed: u32,
    pub chunks: HashMap<(i32, i32), Chunk>,
    pub edits: HashMap<(i32, i32), HashMap<u16, u8>>,
    pub time: f64,
    pub spawn: Vec3,
}

impl World {
    pub fn new(seed: u32) -> Self {
        Self {
            seed,
            chunks: HashMap::new(),
            edits: HashMap::new(),
            time: 0.22 * DAY_LENGTH,
            spawn: Vec3::new(8.5, 80.0, 8.5),
        }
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
        64.0 + cont * 22.0 + hills * (4.0 + 10.0 * mask) + mask * ridge * 30.0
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

    pub fn column_info(&self, x: i32, z: i32) -> ColumnInfo {
        let s = self.seed;
        let fx = x as f32;
        let fz = z as f32;
        let cont = fbm2(fx * 0.0022, fz * 0.0022, 3, s);
        let mask = smoothstep(0.08, 0.5, cont);
        let raw = self.base_height(x, z);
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

        // 0 exactly on the badlands climate boundary, 1 well inside
        let bad_w = smoothstep(0.2, 0.34, temp) * (1.0 - smoothstep(-0.26, -0.12, humid));

        let mut biome = if cont < -0.27 {
            Biome::Ocean
        } else if temp > 0.2 {
            if humid < -0.12 {
                Biome::Badlands
            } else if humid < 0.07 {
                Biome::Desert
            } else {
                Biome::Savanna
            }
        } else if temp < -0.2 {
            if humid > 0.08 { Biome::Taiga } else { Biome::Snowy }
        } else if temp > 0.04 && humid > 0.22 {
            Biome::Jungle
        } else if humid > 0.07 {
            if (-0.12..=0.13).contains(&temp) && weird > 0.02 { Biome::CherryGrove } else { Biome::Forest }
        } else {
            Biome::Plains
        };

        // mesa terraces blend smoothly into the surrounding terrain (no cliff at the border)
        let mut hf = raw;
        if biome == Biome::Badlands {
            let t = ((raw - 64.0) / 5.0).max(0.0);
            let q = t.floor();
            let f = t - q;
            let terraced = 64.0 + (q + smoothstep(0.6, 0.95, f)) * 5.0;
            hf = raw + (terraced - raw) * bad_w;
        }
        let height = (hf.round() as i32).clamp(4, WORLD_HEIGHT as i32 - 6);

        // coast, beach and mountains are decided after the height is known
        if biome == Biome::Ocean && height >= SEA_LEVEL - 3 {
            biome = Biome::Beach;
        } else if biome != Biome::Badlands && biome != Biome::Ocean
            && cont < -0.2 && height <= SEA_LEVEL + 2 && self.near_water(x, z)
        {
            // sandy coast only where water is actually nearby (no inland sand flats)
            biome = Biome::Beach;
        }
        if height > 86 && mask > 0.35 && !matches!(biome, Biome::Ocean | Biome::Beach | Biome::Badlands) {
            biome = Biome::Mountains;
        }
        if biome == Biome::Ocean && height < SEA_LEVEL - 2 && cont > -0.36 {
            biome = Biome::Ocean;
        }
        ColumnInfo { height, biome, temp, blend: if biome == Biome::Badlands { bad_w } else { 0.0 } }
    }

    pub fn ensure_chunk(&mut self, cx: i32, cz: i32) {
        if self.chunks.contains_key(&(cx, cz)) {
            return;
        }
        let chunk = self.generate_chunk(cx, cz);
        self.chunks.insert((cx, cz), chunk);
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            if let Some(n) = self.chunks.get_mut(&(cx + dx, cz + dz)) {
                n.dirty = true;
            }
        }
    }

    fn generate_chunk(&self, cx: i32, cz: i32) -> Chunk {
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
                // near the badlands edge the surface dithers into grass in clumps instead of switching abruptly
                let dither_n = perlin2(wx as f32 * 0.12, wz as f32 * 0.12, s.wrapping_add(939)) * 0.5 + 0.5;
                let dither = dither_n * 0.65 + frand(hash2(wx, wz, s.wrapping_add(940))) * 0.35;
                let surf_bad = col.biome == Biome::Badlands && dither < (col.blend / 0.6).min(1.0);
                let surf_biome = if col.biome == Biome::Badlands && !surf_bad { Biome::Plains } else { col.biome };
                cols[lz * CHUNK_SIZE + lx] = (col.height, surf_biome, col.temp);
                let h = col.height.min(WORLD_HEIGHT as i32 - 1);
                let snowy = matches!(col.biome, Biome::Snowy | Biome::Taiga);

                let (top_id, sub_id) = match surf_biome {
                    Biome::Beach | Biome::Desert => (SAND, if surf_biome == Biome::Desert { SANDSTONE } else { SAND }),
                    Biome::Badlands => (RED_SAND, TERRA_RED),
                    Biome::Savanna => (SAVANNA_GRASS, DIRT),
                    Biome::Taiga => (PODZOL, DIRT),
                    Biome::Snowy => (SNOW, DIRT),
                    Biome::Ocean => (if hash3(wx, 0, wz, s.wrapping_add(71)) % 3 == 0 { SAND } else { GRAVEL }, GRAVEL),
                    Biome::Mountains => {
                        if col.height > 96 { (SNOW, STONE) } else if col.height > 82 { (STONE, STONE) } else { (GRASS, DIRT) }
                    }
                    _ => (GRASS, DIRT),
                };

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
                if col.height > SEA_LEVEL + 2 && col.biome != Biome::Ocean {
                    let top_cave = (h - 4).min(WORLD_HEIGHT as i32 - 1);
                    let fx = wx as f32;
                    let fz = wz as f32;
                    let mut y = 4;
                    while y <= top_cave {
                        let n1 = fbm3(fx * 0.042, y as f32 * 0.06, fz * 0.042, 2, s.wrapping_add(303));
                        let n2 = perlin3(fx * 0.018, y as f32 * 0.032, fz * 0.018, s.wrapping_add(404));
                        if n1 > 0.36 || n2 > 0.5 {
                            let i = chunk_idx(lx, y as usize, lz);
                            if blocks[i] != BEDROCK {
                                blocks[i] = AIR;
                            }
                        }
                        y += 1;
                    }
                }

                // water and ice
                if col.height < SEA_LEVEL {
                    for y in col.height + 1..=SEA_LEVEL {
                        blocks[chunk_idx(lx, y as usize, lz)] = WATER;
                    }
                    if snowy {
                        blocks[chunk_idx(lx, SEA_LEVEL as usize, lz)] = ICE;
                    }
                }
            }
        }

        // ---- ore veins ----
        let ores: [(u8, u32, i32, i32, i32); 4] = [
            (COAL_ORE, 14, 8, 5, 96),
            (IRON_ORE, 10, 6, 5, 62),
            (GOLD_ORE, 3, 5, 5, 30),
            (DIAMOND_ORE, 2, 4, 4, 15),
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

        // ---- trees ----
        self.place_trees(blocks, cx, cz, x0, z0, &cols);
        // ---- big jungle trees ----
        self.place_jungle_trees(blocks, cx, cz, x0, z0);
        // ---- ice spikes (snowy plains) ----
        self.place_ice_spikes(blocks, cx, cz, x0, z0);
        // ---- landmarks (watchtowers, pyramids) ----
        self.place_structures(blocks, cx, cz, x0, z0);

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
                match biome {
                    Biome::Plains if top == GRASS => {
                        if r < 0.15 { blocks[above] = TALL_GRASS; }
                        else if r < 0.175 { blocks[above] = if hv & 1 == 0 { POPPY } else { DANDELION }; }
                    }
                    Biome::Forest if top == GRASS => {
                        if r < 0.08 { blocks[above] = TALL_GRASS; }
                        else if r < 0.1 { blocks[above] = if hv & 1 == 0 { POPPY } else { DANDELION }; }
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
                    _ => {}
                }
            }
        }

        // player edits win over generation
        if let Some(map) = self.edits.get(&(cx, cz)) {
            for (&idx, &id) in map {
                blocks[idx as usize] = id;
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
                if col.height <= SEA_LEVEL + 1 || col.height > WORLD_HEIGHT as i32 - 14 {
                    continue;
                }
                let prob = match col.biome {
                    Biome::Forest => 0.58,
                    Biome::Plains => 0.035,
                    Biome::CherryGrove => 0.42,
                    Biome::Savanna => 0.2,
                    Biome::Snowy => 0.05,
                    Biome::Taiga => 0.5,
                    Biome::Mountains => 0.1,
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
                        // oak / birch (forest, plains)
                        let (trunk_id, leaf_id, trunk_h) = if kind % 4 == 0 {
                            (BIRCH_LOG, BIRCH_LEAVES, 5 + (kind % 2) as i32)
                        } else {
                            (OAK_LOG, OAK_LEAVES, 4 + (kind % 3) as i32)
                        };
                        for y in 1..=trunk_h {
                            self.stamp(blocks, cx, cz, wx, h + y, wz, trunk_id, true);
                        }
                        let t = top + trunk_h;
                        for dy in -2i32..=1 {
                            let y = t + dy;
                            let rad: i32 = if dy <= -1 { 2 } else { 1 };
                            for dz in -rad..=rad {
                                for dx in -rad..=rad {
                                    if rad == 2 && dx.abs() == 2 && dz.abs() == 2 { continue; }
                                    if dy == 1 && dx != 0 && dz != 0 { continue; }
                                    self.stamp(blocks, cx, cz, wx + dx, y, wz + dz, leaf_id, false);
                                }
                            }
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
                if col.biome != Biome::Snowy || col.height <= SEA_LEVEL + 1 || col.height > WORLD_HEIGHT as i32 - 16 {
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

    fn place_structures(&self, blocks: &mut [u8], cx: i32, cz: i32, x0: i32, z0: i32) {
        let s = self.seed;
        let rx0 = (x0 - 8).div_euclid(REGION);
        let rx1 = (x0 + CHUNK_SIZE as i32 + 8).div_euclid(REGION);
        let rz0 = (z0 - 8).div_euclid(REGION);
        let rz1 = (z0 + CHUNK_SIZE as i32 + 8).div_euclid(REGION);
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
            }
        }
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
        if chunk.blocks[idx] == id {
            return false;
        }
        chunk.blocks[idx] = id;
        chunk.dirty = true;
        self.edits.entry((cx, cz)).or_default().insert(idx as u16, id);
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

    pub fn raycast(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<RayHit> {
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
                if !is_liquid(id) {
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

    pub fn save(&self, path: &str, player: &crate::player::PlayerSave) -> std::io::Result<()> {
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(b"MCR1");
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
        fs::write(path, out)
    }

    pub fn load(path: &str) -> Option<(World, crate::player::PlayerSave)> {
        let mut data = Vec::new();
        fs::File::open(path).ok()?.read_to_end(&mut data).ok()?;
        let mut r = Cursor { data: &data, pos: 0 };
        if r.take(4)? != b"MCR1" {
            return None;
        }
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
        let player = crate::player::PlayerSave::read(&mut r)?;
        let mut world = World::new(seed);
        world.time = time.rem_euclid(DAY_LENGTH);
        world.spawn = Vec3::new(sx, sy, sz);
        world.edits = edits;
        Some((world, player))
    }

    /// Sun direction for the current time of day (unit vector pointing to the sun).
    pub fn sun_dir(&self) -> Vec3 {
        let a = (self.time / DAY_LENGTH) as f32 * std::f32::consts::TAU;
        Vec3::new(a.cos(), a.sin(), 0.28).normalize()
    }

    /// 0 at night, 1 at full day.
    pub fn daylight(&self) -> f32 {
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
                    if !pair_ok {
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
}
