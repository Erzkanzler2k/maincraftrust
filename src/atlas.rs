// Procedural 256x256 texture atlas (16x16 tiles of 16x16 pixels).
// Everything is painted in code so the game ships without external assets.

use crate::noise::{frand, hash2};

pub const TILE: usize = 16;
pub const COLS: usize = 16;
pub const SIZE: usize = TILE * COLS;

pub mod t {
    pub const GRASS_TOP: u8 = 0;
    pub const GRASS_SIDE: u8 = 1;
    pub const DIRT: u8 = 2;
    pub const STONE: u8 = 3;
    pub const COBBLE: u8 = 4;
    pub const SAND: u8 = 5;
    pub const SANDSTONE_SIDE: u8 = 6;
    pub const SANDSTONE_TOP: u8 = 7;
    pub const GRAVEL: u8 = 8;
    pub const LOG_SIDE: u8 = 9;
    pub const LOG_TOP: u8 = 10;
    pub const LEAVES: u8 = 11;
    pub const PLANKS: u8 = 12;
    pub const BIRCH_SIDE: u8 = 13;
    pub const BIRCH_TOP: u8 = 14;
    pub const BIRCH_LEAVES: u8 = 15;
    pub const WATER: u8 = 16;
    pub const GLASS: u8 = 17;
    pub const SNOW: u8 = 18;
    pub const ICE: u8 = 19;
    pub const BEDROCK: u8 = 20;
    pub const COAL_ORE: u8 = 21;
    pub const IRON_ORE: u8 = 22;
    pub const GOLD_ORE: u8 = 23;
    pub const DIAMOND_ORE: u8 = 24;
    pub const BRICKS: u8 = 25;
    pub const STONE_BRICKS: u8 = 26;
    pub const CRAFT_TOP: u8 = 27;
    pub const CRAFT_SIDE: u8 = 28;
    pub const FURNACE_SIDE: u8 = 29;
    pub const FURNACE_FRONT: u8 = 30;
    pub const FURNACE_TOP: u8 = 31;
    pub const BOOKSHELF: u8 = 32;
    pub const TALL_GRASS: u8 = 33;
    pub const POPPY: u8 = 34;
    pub const DANDELION: u8 = 35;
    pub const CACTUS_SIDE: u8 = 36;
    pub const CACTUS_TOP: u8 = 37;
    pub const DEAD_BUSH: u8 = 38;
    pub const OBSIDIAN: u8 = 39;
    pub const WOOL_WHITE: u8 = 40;
    // 40..47 = wool colours
    pub const SOLID: u8 = 48;
    pub const PIG_SKIN: u8 = 49;
    pub const PIG_FACE: u8 = 50;
    pub const SHEEP_WOOL: u8 = 51;
    pub const SHEEP_FACE: u8 = 52;
    pub const ZOMBIE_SKIN: u8 = 53;
    pub const ZOMBIE_FACE: u8 = 54;
    pub const COW_SKIN: u8 = 55;
    pub const COW_FACE: u8 = 56;
    pub const LEG_DARK: u8 = 57;
    // material blocks (free gap tiles 58..63)
    pub const COPPER_BLOCK: u8 = 58;
    pub const OXIDIZED_COPPER: u8 = 59;
    pub const BRONZE_BLOCK: u8 = 60;
    pub const STEEL_BLOCK: u8 = 61;
    pub const MARBLE: u8 = 62;
    pub const POLISHED_MARBLE: u8 = 63;
    // biome blocks (new row of the atlas)
    pub const RED_SAND: u8 = 64;
    pub const TERRA_WHITE: u8 = 65;
    pub const TERRA_ORANGE: u8 = 66;
    pub const TERRA_YELLOW: u8 = 67;
    pub const TERRA_RED: u8 = 68;
    pub const TERRA_BROWN: u8 = 69;
    pub const CHERRY_SIDE: u8 = 70;
    pub const CHERRY_TOP: u8 = 71;
    pub const CHERRY_LEAVES: u8 = 72;
    pub const JUNGLE_SIDE: u8 = 73;
    pub const JUNGLE_TOP: u8 = 74;
    pub const JUNGLE_LEAVES: u8 = 75;
    pub const ACACIA_LEAVES: u8 = 76;
    pub const DRY_GRASS: u8 = 77;
    pub const FERN: u8 = 78;
    pub const PODZOL_TOP: u8 = 79;
    pub const PODZOL_SIDE: u8 = 80;
    pub const GOLD_BLOCK: u8 = 81;
    pub const SAVANNA_TOP: u8 = 82;
    pub const SAVANNA_SIDE: u8 = 83;
    // items (not blocks)
    pub const STICK: u8 = 84;
    pub const COAL: u8 = 85;
    pub const IRON_INGOT: u8 = 86;
    pub const GOLD_INGOT: u8 = 87;
    pub const DIAMOND: u8 = 88;
    pub const RAW_IRON: u8 = 89;
    pub const RAW_GOLD: u8 = 90;
    // material blocks (free gap tiles 91..95)
    pub const SLATE: u8 = 91;
    pub const POLISHED_SLATE: u8 = 92;
    pub const CRYSTAL_BLOCK: u8 = 93;
    pub const GLOW_CRYSTAL: u8 = 94;
    pub const DARK_GLASS: u8 = 95;
    /// 16 tool tiles: TOOL_BASE + tier * 4 + kind (0 pickaxe, 1 axe, 2 shovel, 3 sword)
    pub const TOOL_BASE: u8 = 96;
    /// 7 food tiles: raw/cooked pork, raw/cooked beef, raw/cooked mutton, rotten flesh
    pub const FOOD_BASE: u8 = 112;
    // player skin (inventory preview)
    pub const PLAYER_FACE: u8 = 120;
    pub const PLAYER_HAIR: u8 = 121;
    pub const PLAYER_SKIN: u8 = 122;
    pub const PLAYER_SHIRT: u8 = 123;
    pub const PLAYER_PANTS: u8 = 124;
    pub const PLAYER_SHOES: u8 = 125;
    // village blocks (row 7, cols 14-15 and row 8, cols 0-1)
    pub const CHEST_SIDE: u8 = 126;
    pub const CHEST_TOP: u8 = 127;
    pub const CHEST_FRONT: u8 = 128;
    pub const FARMLAND_TOP: u8 = 129;
    pub const MOSSY_COBBLE: u8 = 130;
    pub const SPAWNER: u8 = 131;
    // new mobs & their drops (row 8, cols 4-11)
    pub const BONE: u8 = 132;
    pub const STRING: u8 = 133;
    pub const SKELETON_SKIN: u8 = 134;
    pub const SKELETON_FACE: u8 = 135;
    pub const SPIDER_SKIN: u8 = 136;
    pub const SPIDER_FACE: u8 = 137;
    pub const CREEPER_SKIN: u8 = 138;
    pub const CREEPER_FACE: u8 = 139;
    // cave decoration & bats (row 8 cols 12-15, row 9 col 0-1)
    pub const STALAGMITE: u8 = 140;
    pub const STALACTITE: u8 = 141;
    pub const GLOW_MUSHROOM: u8 = 142;
    pub const CAVE_MUSHROOM: u8 = 143;
    pub const CAVE_MOSS: u8 = 144;
    pub const BAT_SKIN: u8 = 145;
    pub const TORCH: u8 = 146;
    /// bright lava crust tile (source and flowing lava blocks)
    pub const LAVA: u8 = 147;
    // redstone tiles (row 9 cols 4-12, item tile row 9 col 13)
    pub const REDSTONE_ORE: u8 = 148;
    pub const REDSTONE_WIRE: u8 = 149;
    pub const REDSTONE_TORCH: u8 = 150;
    pub const LEVER: u8 = 151;
    pub const REDSTONE_LAMP_OFF: u8 = 152;
    pub const REDSTONE_LAMP_ON: u8 = 153;
    pub const DOOR_CLOSED: u8 = 154;
    pub const DOOR_OPEN: u8 = 155;
    pub const REDSTONE_DUST: u8 = 156;
    // nether blocks, items and mobs (row 9 cols 14-15, row 10 cols 0-10)
    pub const NETHERRACK: u8 = 157;
    pub const SOUL_SAND: u8 = 158;
    pub const GLOWSTONE: u8 = 159;
    pub const NETHER_BRICK: u8 = 160;
    pub const NETHER_QUARTZ_ORE: u8 = 161;
    pub const NETHER_PORTAL: u8 = 162;
    pub const QUARTZ: u8 = 163;
    pub const IGNITER: u8 = 164;
    pub const PIGLIN_SKIN: u8 = 165;
    pub const PIGLIN_FACE: u8 = 166;
    pub const WITHER_SKIN: u8 = 167;
    pub const WITHER_FACE: u8 = 168;
    // redstone mechanics (row 10 cols 11-17)
    pub const PISTON: u8 = 169;
    pub const STICKY_PISTON: u8 = 170;
    pub const PISTON_HEAD: u8 = 171;
    pub const PRESSURE_PLATE_OFF: u8 = 172;
    pub const PRESSURE_PLATE_ON: u8 = 173;
    pub const REPEATER_OFF: u8 = 174;
    pub const REPEATER_ON: u8 = 175;
    // fire and buckets (row 10 cols 18-21)
    pub const FIRE: u8 = 176;
    pub const BUCKET: u8 = 177;
    pub const WATER_BUCKET: u8 = 178;
    pub const LAVA_BUCKET: u8 = 179;
    pub const TNT: u8 = 180;
    pub const TNT_ARMED: u8 = 181;
    pub const OBSERVER: u8 = 182;
    pub const OBSERVER_ON: u8 = 183;
    pub const BOW: u8 = 184;
    pub const ARROW: u8 = 185;
    /// 12 armor tiles: ARMOR_BASE + tier * 4 + kind (helmet, chestplate, leggings, boots)
    pub const ARMOR_BASE: u8 = 186;
    // new-biome blocks (row 12 cols 6-10)
    pub const BAMBOO: u8 = 198;
    pub const MUD: u8 = 199;
    pub const MUSHROOM_STEM: u8 = 200;
    pub const MUSHROOM_CAP_RED: u8 = 201;
    pub const MUSHROOM_CAP_BROWN: u8 = 202;
    pub const GEODE_SHELL: u8 = 203;
    pub const AMETHYST_BLOCK: u8 = 204;
    pub const PRISMARINE: u8 = 205;
    pub const SEA_LANTERN: u8 = 206;
    /// preview-only armor material plates (cloth, iron, diamond)
    pub const ARMOR_CLOTH: u8 = 207;
    pub const ARMOR_IRON: u8 = 208;
    pub const ARMOR_DIAMOND: u8 = 209;
    // new mobs: wolf, iron golem, horse (210..215)
    pub const WOLF_SKIN: u8 = 210;
    pub const WOLF_FACE: u8 = 211;
    pub const GOLEM_SKIN: u8 = 212;
    pub const GOLEM_FACE: u8 = 213;
    pub const HORSE_SKIN: u8 = 214;
    pub const HORSE_FACE: u8 = 215;
    // new items & blocks
    pub const COPPER_ORE: u8 = 216;
    pub const RAW_COPPER: u8 = 217;
    pub const COPPER_INGOT: u8 = 218;
    pub const COPPER_TOOL_BASE: u8 = 219; // 4 tiles: pickaxe, axe, shovel, sword
    pub const OBSIDIAN_TOOL_BASE: u8 = 223;
    pub const SPEAR: u8 = 227;
    pub const HAMMER: u8 = 228;
    pub const SHIELD: u8 = 229;
    pub const COMPASS: u8 = 230;
    pub const CLOCK: u8 = 231;
    pub const LANTERN: u8 = 232;
    pub const ROPE_LADDER: u8 = 233;
    pub const BACKPACK: u8 = 234;
    pub const OAK_STAIRS: u8 = 235;
    pub const OAK_SLAB: u8 = 236;
    pub const OAK_FENCE: u8 = 237;
    pub const OAK_TRAPDOOR: u8 = 238;
    pub const GLASS_PANE: u8 = 239;
    pub const BARREL: u8 = 240;
    pub const TABLE: u8 = 241;
    pub const KELP: u8 = 242;
    pub const SEAGRASS: u8 = 243;
    pub const BLUE_FLOWER: u8 = 244;
    pub const WHITE_FLOWER: u8 = 245;
    pub const AUTUMN_LEAVES: u8 = 246;
    pub const AUTUMN_LOG_SIDE: u8 = 247;
    pub const AUTUMN_LOG_TOP: u8 = 248;
    pub const MYCELIUM_TOP: u8 = 249;
    pub const MYCELIUM_SIDE: u8 = 250;
    pub const END_STONE: u8 = 251;
    pub const END_PORTAL: u8 = 252;
    pub const RAILS: u8 = 119;
}

pub type Rgba = [u8; 4];

#[inline]
fn shade(c: [u8; 3], d: f32) -> Rgba {
    let f = |v: u8| -> u8 { (v as f32 + d).clamp(0.0, 255.0) as u8 };
    [f(c[0]), f(c[1]), f(c[2]), 255]
}

#[inline]
fn set(buf: &mut [u8], tile: u8, x: usize, y: usize, c: Rgba) {
    if x >= TILE || y >= TILE {
        return;
    }
    let px = (tile as usize % COLS) * TILE + x;
    let py = (tile as usize / COLS) * TILE + y;
    let i = (py * SIZE + px) * 4;
    buf[i..i + 4].copy_from_slice(&c);
}

struct Painter<'a> {
    buf: &'a mut [u8],
    tile: u8,
}

impl<'a> Painter<'a> {
    fn h(&self, x: usize, y: usize, salt: u32) -> u32 {
        hash2(x as i32 + self.tile as i32 * 131, y as i32, salt)
    }
    fn noise(&self, x: usize, y: usize, salt: u32) -> f32 {
        frand(self.h(x, y, salt))
    }
    fn put(&mut self, x: usize, y: usize, c: Rgba) {
        set(self.buf, self.tile, x, y, c);
    }
    /// Filled noise texture: 2x2 pixel blobs (coarse noise) with a little per-pixel grain,
    /// which reads as hand-pixelled clusters instead of television static.
    fn fill_noise(&mut self, base: [u8; 3], amp: f32, salt: u32) {
        for y in 0..TILE {
            for x in 0..TILE {
                let coarse = frand(self.h(x / 2, y / 2, salt.wrapping_add(77))) - 0.5;
                let fine = self.noise(x, y, salt) - 0.5;
                let d = coarse * amp * 0.8 + fine * amp * 0.3;
                self.put(x, y, shade(base, d));
            }
        }
    }
    fn rect(&mut self, x0: usize, y0: usize, x1: usize, y1: usize, c: Rgba) {
        for y in y0..y1 {
            for x in x0..x1 {
                self.put(x, y, c);
            }
        }
    }
    fn clear(&mut self) {
        self.rect(0, 0, TILE, TILE, [0, 0, 0, 0]);
    }
}

fn ore(p: &mut Painter, color: [u8; 3], salt: u32) {
    p.fill_noise([128, 128, 128], 26.0, 11);
    for y in 0..TILE {
        for x in 0..TILE {
            let blob = frand(hash2((x / 2) as i32, (y / 2) as i32, salt));
            let inside = frand(hash2((x / 4) as i32 + 7, (y / 4) as i32 + 3, salt));
            if blob < 0.34 && inside < 0.62 {
                let d = (p.noise(x, y, salt + 1) - 0.5) * 30.0;
                p.put(x, y, shade(color, d));
            }
        }
    }
}

fn wool(p: &mut Painter, base: [u8; 3], salt: u32) {
    for y in 0..TILE {
        for x in 0..TILE {
            let weave = if (x + y) % 4 == 0 { -6.0 } else { 0.0 };
            let d = (p.noise(x, y, salt) - 0.5) * 16.0 + weave;
            p.put(x, y, shade(base, d));
        }
    }
}

fn fence_face(p: &mut Painter, skin: [u8; 3], accent: [u8; 3], salt: u32) {
    p.fill_noise(skin, 14.0, salt);
    // eyes
    for y in 5..7 {
        for x in 0..TILE {
            if (3..5).contains(&x) || (10..12).contains(&x) {
                p.put(x, y, [20, 20, 24, 255]);
            }
        }
    }
    // snout / mouth area
    for y in 9..12 {
        for x in 5..11 {
            let d = (p.noise(x, y, salt + 5) - 0.5) * 12.0;
            p.put(x, y, shade(accent, d));
        }
    }
    for x in 5..11 {
        p.put(x, 11, [60, 40, 40, 255]);
    }
    for y in 9..11 {
        p.put(6, y, [30, 20, 20, 255]);
        p.put(9, y, [30, 20, 20, 255]);
    }
}

/// Clustered foliage: each 2x2 cell is a small leaf clump (highlight/mid/shadow tone) or a
/// see-through gap, so crowns read as leafy masses instead of per-pixel television static.
fn leaves(p: &mut Painter, hi: [u8; 3], mid: [u8; 3], lo: [u8; 3], salt: u32, hole_cells: u32) {
    for y in 0..TILE {
        for x in 0..TILE {
            if p.h(x / 2, y / 2, salt) % 100 < hole_cells {
                p.put(x, y, [0, 0, 0, 0]);
                continue;
            }
            let clump = p.h(x / 2, y / 2, salt + 1) % 100;
            let mut base = if clump < 30 { hi } else if clump < 72 { mid } else { lo };
            // a few single bright specks inside clumps
            if p.h(x, y, salt + 2) % 29 == 0 {
                base = hi;
            }
            p.put(x, y, shade(base, (p.noise(x, y, salt + 3) - 0.5) * 12.0));
        }
    }
}


#[inline]
fn get(buf: &[u8], tile: u8, x: usize, y: usize) -> Rgba {
    let px = (tile as usize % COLS) * TILE + x;
    let py = (tile as usize / COLS) * TILE + y;
    let i = (py * SIZE + px) * 4;
    [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
}

#[inline]
fn adjust(buf: &mut [u8], tile: u8, x: usize, y: usize, d: f32) {
    let c = get(buf, tile, x, y);
    if c[3] == 0 {
        return;
    }
    let f = |v: u8| (v as f32 + d).clamp(0.0, 255.0) as u8;
    set(buf, tile, x, y, [f(c[0]), f(c[1]), f(c[2]), c[3]]);
}

/// Second-detail pass over the core terrain tiles: bevels on masonry, plank grain + nails,
/// knots and cracks in wood, mineral specks/veins in stone, pebbles in dirt and ore-nugget
/// highlights. Keeps every tile's average hue intact (existing colour checks still pass).
fn polish_tiles(buf: &mut [u8]) {
    // stone: cracks + mineral light/dark specks
    for y in 0..TILE {
        for x in 0..TILE {
            let h = frand(hash2(x as i32, y as i32, 4101));
            if h > 0.90 {
                adjust(buf, t::STONE, x, y, 16.0);
            } else if h < 0.07 {
                adjust(buf, t::STONE, x, y, -12.0);
            }
        }
    }
    for &(x, y) in &[(4usize, 3usize), (5, 4), (6, 4), (7, 5), (8, 6), (11, 10), (12, 11), (12, 12)] {
        adjust(buf, t::STONE, x, y, -22.0);
    }
    // cobblestone: light from top-left, shadow on bottom-right of every stone cell
    for y in 0..TILE {
        for x in 0..TILE {
            let row = y / 4;
            let xo = if row % 2 == 0 { x } else { (x + 2) % TILE };
            if xo % 5 == 0 || y % 4 == 0 {
                continue;
            }
            if y % 4 == 1 || xo % 5 == 1 {
                adjust(buf, t::COBBLE, x, y, 15.0);
            }
            if y % 4 == 3 || xo % 5 == 4 {
                adjust(buf, t::COBBLE, x, y, -13.0);
            }
        }
    }
    // dirt: small embedded pebbles with a shadow pixel underneath
    for i in 0..7u32 {
        let x = 1 + (hash2(i as i32, 3, 4110) % 14) as usize;
        let y = 1 + (hash2(i as i32, 7, 4111) % 14) as usize;
        adjust(buf, t::DIRT, x, y, 18.0);
        adjust(buf, t::DIRT, (x + 1) % TILE, y, 10.0);
        adjust(buf, t::DIRT, x, (y + 1) % TILE, -16.0);
    }
    // grass top: individual blades
    for y in 0..TILE {
        for x in 0..TILE {
            let m = hash2(x as i32, y as i32, 4120) % 100;
            if m < 14 {
                adjust(buf, t::GRASS_TOP, x, y, 14.0);
            } else if m > 89 {
                adjust(buf, t::GRASS_TOP, x, y, -12.0);
            }
        }
    }
    // sand: soft wind ripples
    for y in 0..TILE {
        for x in 0..TILE {
            let band = (x as f32 * 0.55 + (y as f32 * 0.9).sin() * 1.6).sin();
            if band > 0.72 {
                adjust(buf, t::SAND, x, y, 9.0);
            } else if band < -0.72 {
                adjust(buf, t::SAND, x, y, -9.0);
            }
        }
    }
    // gravel: pebble facets (bright top-left, dark bottom-right)
    for y in 0..TILE {
        for x in 0..TILE {
            if x % 2 == 0 && y % 2 == 0 {
                adjust(buf, t::GRAVEL, x, y, 14.0);
            } else if x % 2 == 1 && y % 2 == 1 {
                adjust(buf, t::GRAVEL, x, y, -14.0);
            }
        }
    }
    // planks: bevelled plank edges, grain streaks and nail heads
    for y in 0..TILE {
        for x in 0..TILE {
            if y % 4 == 1 {
                adjust(buf, t::PLANKS, x, y, 10.0);
            } else if y % 4 == 3 {
                adjust(buf, t::PLANKS, x, y, -9.0);
            }
            let g = hash2((x / 4) as i32, y as i32, 4130) % 100;
            if y % 4 != 0 && g < 12 {
                adjust(buf, t::PLANKS, x, y, -16.0);
            } else if y % 4 != 0 && g > 90 {
                adjust(buf, t::PLANKS, x, y, 12.0);
            }
        }
    }
    for &yy in &[2usize, 6, 10, 14] {
        adjust(buf, t::PLANKS, 2, yy, -36.0);
        adjust(buf, t::PLANKS, 13, yy, -36.0);
        adjust(buf, t::PLANKS, 2, (yy + 1).min(15), 14.0);
        adjust(buf, t::PLANKS, 13, (yy + 1).min(15), 14.0);
    }
    // log side: brighter bark ridges and two knots
    for y in 0..TILE {
        for x in 0..TILE {
            if frand(hash2(x as i32, 0, 66)) > 0.86 {
                adjust(buf, t::LOG_SIDE, x, y, 14.0);
            }
        }
    }
    for &(kx, ky) in &[(4usize, 5usize), (11, 11)] {
        for dy in 0..2 {
            for dx in 0..2 {
                set(buf, t::LOG_SIDE, kx + dx, ky + dy, [58, 43, 27, 255]);
            }
        }
        set(buf, t::LOG_SIDE, kx, ky, [86, 64, 40, 255]);
    }
    // log top: pith dot and radial cracks
    set(buf, t::LOG_TOP, 7, 7, [112, 86, 54, 255]);
    set(buf, t::LOG_TOP, 8, 8, [112, 86, 54, 255]);
    for &(x, y) in &[(3usize, 7usize), (4, 8), (12, 6), (11, 9), (7, 3), (8, 12)] {
        adjust(buf, t::LOG_TOP, x, y, -18.0);
    }
    // ore nuggets: bevelled bright top-left / dark bottom-right against the grey stone
    for tile in [t::COAL_ORE, t::IRON_ORE, t::GOLD_ORE, t::DIAMOND_ORE] {
        let mut edits: Vec<(usize, usize, f32)> = Vec::new();
        for y in 0..TILE {
            for x in 0..TILE {
                let c = get(buf, tile, x, y);
                let sat = c[0].abs_diff(c[1]) + c[1].abs_diff(c[2]);
                let is_ore = sat > 14 || (tile == t::COAL_ORE && c[0] < 96);
                if !is_ore {
                    continue;
                }
                let is_stone = |n: [u8; 4]| -> bool {
                    n[0].abs_diff(n[1]) + n[1].abs_diff(n[2]) < 10 && n[0] > 90 && n[0] < 190
                };
                let top_left = (y > 0 && is_stone(get(buf, tile, x, y - 1)))
                    || (x > 0 && is_stone(get(buf, tile, x - 1, y)));
                let bot_right = (y < TILE - 1 && is_stone(get(buf, tile, x, y + 1)))
                    || (x < TILE - 1 && is_stone(get(buf, tile, x + 1, y)));
                if top_left {
                    edits.push((x, y, 24.0));
                }
                if bot_right {
                    edits.push((x, y, -20.0));
                }
            }
        }
        for (x, y, d) in edits {
            adjust(buf, tile, x, y, d);
        }
    }
    // bricks: bevelled edges along the mortar
    for y in 0..TILE {
        for x in 0..TILE {
            let row = y / 4;
            let xo = if row % 2 == 0 { x } else { (x + 4) % TILE };
            if y % 4 == 0 || xo % 8 == 0 {
                continue;
            }
            if y % 4 == 1 || xo % 8 == 1 {
                adjust(buf, t::BRICKS, x, y, 14.0);
            } else if y % 4 == 3 || xo % 8 == 7 {
                adjust(buf, t::BRICKS, x, y, -13.0);
            }
        }
    }
    // stone bricks: bevelled edges + a couple of cracks
    for y in 0..TILE {
        for x in 0..TILE {
            let row = y / 8;
            let xo = if row % 2 == 0 { x } else { (x + 4) % TILE };
            if y % 8 == 0 || xo % 8 == 0 {
                continue;
            }
            if y % 8 == 1 || xo % 8 == 1 {
                adjust(buf, t::STONE_BRICKS, x, y, 16.0);
            } else if y % 8 == 7 || xo % 8 == 7 {
                adjust(buf, t::STONE_BRICKS, x, y, -14.0);
            }
        }
    }
    for &(x, y) in &[(3usize, 4usize), (4, 4), (5, 5), (10, 11), (11, 12)] {
        adjust(buf, t::STONE_BRICKS, x, y, -20.0);
    }
    // snow: sparse cool drift lines (stays white)
    for y in 0..TILE {
        for x in 0..TILE {
            let band = (x as f32 * 0.7 + y as f32 * 0.35).sin();
            if band > 0.86 {
                set(buf, t::SNOW, x, y, [230, 236, 246, 255]);
            }
        }
    }
    // bedrock / netherrack / end stone / obsidian detail
    for y in 0..TILE {
        for x in 0..TILE {
            let h = hash2(x as i32, y as i32, 4150) % 100;
            if h < 10 {
                adjust(buf, t::BEDROCK, x, y, -18.0);
            } else if h > 92 {
                adjust(buf, t::BEDROCK, x, y, 16.0);
            }
            let h2 = hash2(x as i32, y as i32, 4160) % 100;
            if h2 < 8 {
                adjust(buf, t::NETHERRACK, x, y, -20.0);
            } else if h2 > 95 {
                set(buf, t::NETHERRACK, x, y, [154, 66, 54, 255]);
            }
            let h3 = hash2(x as i32, y as i32, 4170) % 100;
            if h3 < 9 {
                adjust(buf, t::END_STONE, x, y, -22.0);
            } else if h3 > 93 {
                adjust(buf, t::END_STONE, x, y, 14.0);
            }
        }
    }
    for i in 0..10u32 {
        let x = (hash2(i as i32, 1, 4140) % 16) as usize;
        let y = (hash2(i as i32, 2, 4141) % 16) as usize;
        let c = get(buf, t::OBSIDIAN, x, y);
        set(buf, t::OBSIDIAN, x, y, [c[0].saturating_add(34), c[1].saturating_add(24), c[2].saturating_add(44), 255]);
    }
}

pub fn build_atlas() -> Vec<u8> {
    let mut buf = vec![0u8; SIZE * SIZE * 4];

    // 0 grass top
    {
        let mut p = Painter { buf: &mut buf, tile: t::GRASS_TOP };
        for y in 0..TILE {
            for x in 0..TILE {
                let coarse = frand(p.h(x / 2, y / 2, 1 + 77));
                let fine = p.noise(x, y, 2);
                let v = coarse * 0.8 + fine * 0.3;
                let c = if v > 0.74 {
                    [122, 182, 74]
                } else if v < 0.32 {
                    [76, 134, 50]
                } else {
                    [96, 158, 62]
                };
                p.put(x, y, shade(c, (coarse - 0.5) * 18.0 + (fine - 0.5) * 7.0));
            }
        }
    }
    // 1 grass side
    {
        let mut p = Painter { buf: &mut buf, tile: t::GRASS_SIDE };
        for x in 0..TILE {
            let depth = 3 + (p.h(x, 0, 3) % 3) as usize;
            for y in 0..TILE {
                let n = (p.noise(x, y, 4) - 0.5) * 22.0;
                if y < depth {
                    p.put(x, y, shade([96, 158, 62], n));
                } else if y == depth && p.noise(x, y, 5) > 0.5 {
                    p.put(x, y, shade([84, 142, 54], n));
                } else {
                    p.put(x, y, shade([134, 96, 67], n));
                }
            }
        }
    }
    // 2 dirt
    {
        let mut p = Painter { buf: &mut buf, tile: t::DIRT };
        p.fill_noise([134, 96, 67], 24.0, 6);
        for i in 0..14u32 {
            let x = (p.h(0, 0, 900 + i) % 16) as usize;
            let y = (p.h(1, 0, 901 + i) % 16) as usize;
            p.put(x, y, [110, 76, 52, 255]);
        }
    }
    // 3 stone
    {
        let mut p = Painter { buf: &mut buf, tile: t::STONE };
        p.fill_noise([128, 128, 130], 22.0, 7);
        for y in 0..TILE {
            for x in 0..TILE {
                let v = frand(hash2((x / 3) as i32, (y / 2) as i32, 77));
                if v < 0.12 {
                    p.put(x, y, [108, 108, 112, 255]);
                }
            }
        }
    }
    // 4 cobblestone
    {
        let mut p = Painter { buf: &mut buf, tile: t::COBBLE };
        for y in 0..TILE {
            for x in 0..TILE {
                let row = y / 4;
                let xo = if row % 2 == 0 { x } else { (x + 2) % 16 };
                let cell = hash2((xo / 5) as i32 + row as i32 * 7, row as i32, 44);
                let bright = 104.0 + frand(cell) * 44.0;
                let mortar = xo % 5 == 0 || y % 4 == 0;
                let c = if mortar { bright * 0.62 } else { bright };
                let n = (p.noise(x, y, 8) - 0.5) * 10.0;
                p.put(x, y, [ (c + n) as u8, (c + n) as u8, (c + n + 2.0) as u8, 255]);
            }
        }
    }
    // 5 sand
    {
        let mut p = Painter { buf: &mut buf, tile: t::SAND };
        p.fill_noise([219, 205, 152], 18.0, 9);
        for y in 0..TILE {
            for x in 0..TILE {
                if p.noise(x, y, 10) > 0.9 { p.put(x, y, [198, 180, 126, 255]); }
            }
        }
    }
    // 6 sandstone side
    {
        let mut p = Painter { buf: &mut buf, tile: t::SANDSTONE_SIDE };
        for y in 0..TILE {
            for x in 0..TILE {
                let n = (p.noise(x, y, 12) - 0.5) * 12.0;
                let c = match y % 5 {
                    0 => [190, 172, 120],
                    1 => [228, 215, 164],
                    _ => [214, 199, 148],
                };
                p.put(x, y, shade(c, n));
            }
        }
    }
    // 7 sandstone top
    {
        let mut p = Painter { buf: &mut buf, tile: t::SANDSTONE_TOP };
        p.fill_noise([224, 212, 160], 12.0, 13);
        for y in 0..TILE {
            for x in 0..TILE {
                if x == 0 || y == 0 || x == 15 || y == 15 {
                    p.put(x, y, [200, 185, 134, 255]);
                }
            }
        }
    }
    // 8 gravel
    {
        let mut p = Painter { buf: &mut buf, tile: t::GRAVEL };
        for y in 0..TILE {
            for x in 0..TILE {
                let cell = frand(hash2((x / 2) as i32, (y / 2) as i32, 55));
                let base = 108.0 + cell * 52.0;
                let n = (p.noise(x, y, 14) - 0.5) * 16.0;
                p.put(x, y, [(base + n) as u8, (base * 0.96 + n) as u8, (base * 0.92 + n) as u8, 255]);
            }
        }
    }
    // 9 log side
    {
        let mut p = Painter { buf: &mut buf, tile: t::LOG_SIDE };
        for y in 0..TILE {
            for x in 0..TILE {
                let streak = frand(hash2(x as i32, 0, 66));
                let n = (p.noise(x, y, 15) - 0.5) * 16.0;
                let base = 88.0 + streak * 30.0;
                let c = if streak < 0.14 { [56, 42, 26] } else { [(base + n) as u8, (base * 0.76 + n) as u8, (base * 0.46 + n) as u8] };
                p.put(x, y, [c[0], c[1], c[2], 255]);
            }
        }
    }
    // 10 log top
    {
        let mut p = Painter { buf: &mut buf, tile: t::LOG_TOP };
        for y in 0..TILE {
            for x in 0..TILE {
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 7.5;
                let r = (dx * dx + dy * dy).sqrt();
                let c = if r > 7.4 {
                    [88, 66, 40]
                } else if ((r * 1.1) as i32 + (p.h(x, y, 16) % 2) as i32) % 2 == 0 {
                    [176, 142, 92]
                } else {
                    [150, 118, 72]
                };
                p.put(x, y, shade(c, (p.noise(x, y, 17) - 0.5) * 10.0));
            }
        }
    }
    // 11/15 leaves
    {
        let mut p = Painter { buf: &mut buf, tile: t::LEAVES };
        leaves(&mut p, [86, 154, 60], [58, 124, 44], [39, 92, 33], 100, 20);
    }
    {
        let mut p = Painter { buf: &mut buf, tile: t::BIRCH_LEAVES };
        leaves(&mut p, [148, 192, 98], [114, 164, 76], [88, 136, 60], 200, 18);
    }
    // 12 planks
    {
        let mut p = Painter { buf: &mut buf, tile: t::PLANKS };
        for y in 0..TILE {
            for x in 0..TILE {
                let n = (p.noise(x, y, 18) - 0.5) * 14.0;
                let grain = if p.noise(x / 3, y, 19) > 0.8 { -16.0 } else { 0.0 };
                let c = if y % 4 == 0 { [116, 90, 52] } else { [162, 130, 78] };
                p.put(x, y, shade(c, n + grain));
            }
        }
    }
    // 13 birch side
    {
        let mut p = Painter { buf: &mut buf, tile: t::BIRCH_SIDE };
        for y in 0..TILE {
            for x in 0..TILE {
                let n = (p.noise(x, y, 20) - 0.5) * 16.0;
                let mark = p.h(x / 3, y, 21) % 9 == 0 && p.noise(x, y, 22) > 0.35;
                let c = if mark { [52, 50, 46] } else { [220, 215, 205] };
                p.put(x, y, shade(c, n));
            }
        }
    }
    // 14 birch top
    {
        let mut p = Painter { buf: &mut buf, tile: t::BIRCH_TOP };
        for y in 0..TILE {
            for x in 0..TILE {
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 7.5;
                let r = (dx * dx + dy * dy).sqrt();
                let c = if r > 7.4 {
                    [220, 215, 205]
                } else if ((r * 1.1) as i32 + (p.h(x, y, 23) % 2) as i32) % 2 == 0 {
                    [206, 190, 146]
                } else {
                    [182, 166, 122]
                };
                p.put(x, y, shade(c, (p.noise(x, y, 24) - 0.5) * 8.0));
            }
        }
    }
    // 16 water
    {
        let mut p = Painter { buf: &mut buf, tile: t::WATER };
        for y in 0..TILE {
            for x in 0..TILE {
                let wave = ((x as f32 * 0.7 + y as f32 * 0.35).sin() * 0.5 + 0.5);
                let n = (p.noise(x, y, 25) - 0.5) * 8.0;
                let (rgb, a) = if wave > 0.84 { ([80u8, 146, 226], 180u8) } else { ([42u8, 100, 190], 168u8) };
                let c = shade(rgb, n);
                p.put(x, y, [c[0], c[1], c[2], a]);
            }
        }
    }
    // 17 glass
    {
        let mut p = Painter { buf: &mut buf, tile: t::GLASS };
        p.clear();
        for i in 0..TILE {
            for (x, y) in [(i, 0), (i, 15), (0, i), (15, i)] {
                p.put(x, y, [206, 236, 246, 255]);
            }
        }
        for i in 1..TILE - 1 {
            for (x, y) in [(i, 1), (i, 14), (1, i), (14, i)] {
                if (i + y) % 5 != 0 {
                    p.put(x, y, [176, 214, 232, 255]);
                }
            }
        }
        for i in 0..5 {
            p.put(3 + i, 6 - i + 2, [236, 248, 252, 255]);
            p.put(4 + i, 6 - i + 2, [236, 248, 252, 255]);
        }
    }
    // 18 snow
    {
        let mut p = Painter { buf: &mut buf, tile: t::SNOW };
        p.fill_noise([240, 244, 250], 10.0, 26);
    }
    // 19 ice
    {
        let mut p = Painter { buf: &mut buf, tile: t::ICE };
        p.fill_noise([140, 190, 240], 18.0, 27);
        for y in 0..TILE {
            for x in 0..TILE {
                let crack = (x + 2 * y) % 11 == 0 || (2 * x + y) % 13 == 0;
                if crack && p.noise(x, y, 28) > 0.35 {
                    p.put(x, y, [206, 228, 250, 255]);
                }
            }
        }
    }
    // 20 bedrock
    {
        let mut p = Painter { buf: &mut buf, tile: t::BEDROCK };
        for y in 0..TILE {
            for x in 0..TILE {
                let v = frand(hash2((x / 2) as i32, (y / 2) as i32, 99));
                let base = 46.0 + v * 50.0;
                let n = (p.noise(x, y, 29) - 0.5) * 14.0;
                let c = (base + n) as u8;
                p.put(x, y, [c, c, c.saturating_add(4), 255]);
            }
        }
    }
    // 21..24 ores
    for (tile, color, salt) in [
        (t::COAL_ORE, [34u8, 34, 38], 300u32),
        (t::IRON_ORE, [202, 152, 118], 310),
        (t::GOLD_ORE, [246, 206, 66], 320),
        (t::DIAMOND_ORE, [86, 220, 226], 330),
    ] {
        let mut p = Painter { buf: &mut buf, tile };
        ore(&mut p, color, salt);
    }
    // 25 bricks
    {
        let mut p = Painter { buf: &mut buf, tile: t::BRICKS };
        for y in 0..TILE {
            for x in 0..TILE {
                let row = y / 4;
                let xo = if row % 2 == 0 { x } else { (x + 4) % 16 };
                let mortar = y % 4 == 0 || xo % 8 == 0;
                let n = (p.noise(x, y, 30) - 0.5) * 16.0;
                let c = if mortar {
                    [188u8, 180, 170]
                } else {
                    let d = (p.noise(xo / 8, row, 31) - 0.5) * 26.0;
                    let f = |v: u8| (v as f32 + d).clamp(0.0, 255.0) as u8;
                    [f(154), f(74), f(62)]
                };
                p.put(x, y, shade(c, n));
            }
        }
    }
    // 26 stone bricks
    {
        let mut p = Painter { buf: &mut buf, tile: t::STONE_BRICKS };
        for y in 0..TILE {
            for x in 0..TILE {
                let row = y / 8;
                let xo = if row % 2 == 0 { x } else { (x + 4) % 16 };
                let mortar = y % 8 == 0 || xo % 8 == 0;
                let n = (p.noise(x, y, 32) - 0.5) * 18.0;
                let c = if mortar { [86, 86, 90] } else { [126, 126, 128] };
                p.put(x, y, shade(c, n));
            }
        }
    }
    // 27 crafting table top
    {
        let mut p = Painter { buf: &mut buf, tile: t::CRAFT_TOP };
        for y in 0..TILE {
            for x in 0..TILE {
                let n = (p.noise(x, y, 33) - 0.5) * 12.0;
                let border = x == 0 || y == 0 || x == 15 || y == 15;
                let grid = x == 5 || x == 10 || y == 5 || y == 10;
                let c = if border { [92, 64, 36] } else if grid { [118, 86, 50] } else { [172, 136, 82] };
                p.put(x, y, shade(c, n));
            }
        }
    }
    // 28 crafting table side
    {
        let mut p = Painter { buf: &mut buf, tile: t::CRAFT_SIDE };
        for y in 0..TILE {
            for x in 0..TILE {
                let n = (p.noise(x, y, 34) - 0.5) * 12.0;
                let c = if y < 3 { [92, 64, 36] } else if y % 4 == 0 { [116, 88, 52] } else { [162, 128, 78] };
                p.put(x, y, shade(c, n));
            }
        }
        // hanging tools (dark silhouettes)
        for (x, y) in [(3, 5), (3, 6), (3, 7), (4, 7), (5, 7), (6, 7), (11, 5), (11, 6), (11, 7), (11, 8), (12, 4), (12, 5), (13, 4), (13, 5)] {
            p.put(x, y, [64, 64, 70, 255]);
        }
    }
    // 29 furnace side
    {
        let mut p = Painter { buf: &mut buf, tile: t::FURNACE_SIDE };
        for y in 0..TILE {
            for x in 0..TILE {
                let row = y / 4;
                let xo = if row % 2 == 0 { x } else { (x + 3) % 16 };
                let cell = 96.0 + frand(hash2((xo / 4) as i32, row as i32, 303)) * 36.0;
                let mortar = xo % 4 == 0 || y % 4 == 0;
                let c = (if mortar { cell * 0.65 } else { cell }) as u8;
                p.put(x, y, [c, c, c.saturating_add(2), 255]);
            }
        }
    }
    // 30 furnace front
    {
        let mut p = Painter { buf: &mut buf, tile: t::FURNACE_FRONT };
        for y in 0..TILE {
            for x in 0..TILE {
                let row = y / 4;
                let xo = if row % 2 == 0 { x } else { (x + 3) % 16 };
                let cell = 98.0 + frand(hash2((xo / 4) as i32, row as i32, 304)) * 34.0;
                let mortar = xo % 4 == 0 || y % 4 == 0;
                let c = (if mortar { cell * 0.65 } else { cell }) as u8;
                p.put(x, y, [c, c, c.saturating_add(2), 255]);
            }
        }
        p.rect(3, 6, 13, 14, [94, 92, 90, 255]);
        p.rect(4, 7, 12, 13, [24, 22, 22, 255]);
        for x in 5..11 {
            p.put(x, 11, [255, 150, 46, 255]);
            if x % 2 == 0 { p.put(x, 10, [255, 196, 70, 255]); }
        }
    }
    // 31 furnace top
    {
        let mut p = Painter { buf: &mut buf, tile: t::FURNACE_TOP };
        for y in 0..TILE {
            for x in 0..TILE {
                let n = (p.noise(x, y, 35) - 0.5) * 18.0;
                let border = x == 0 || y == 0 || x == 15 || y == 15;
                let c = if border { [86, 86, 88] } else { [118, 118, 120] };
                p.put(x, y, shade(c, n));
            }
        }
    }
    // 126/127/128 chest side/top/front (warm wood with a dark frame and an iron latch)
    {
        let mut p = Painter { buf: &mut buf, tile: t::CHEST_SIDE };
        for y in 0..TILE {
            for x in 0..TILE {
                let n = (p.noise(x, y, 360) - 0.5) * 14.0;
                let seam = x % 4 == 0 || y == 0 || y == 15 || x == 0 || x == 15;
                let edge = x == 0 || x == 15 || y == 0 || y == 15;
                let c = if edge { [104, 72, 38] } else if seam { [126, 90, 48] } else { [166, 122, 64] };
                p.put(x, y, shade(c, n));
            }
        }
    }
    {
        let mut p = Painter { buf: &mut buf, tile: t::CHEST_TOP };
        for y in 0..TILE {
            for x in 0..TILE {
                let n = (p.noise(x, y, 361) - 0.5) * 14.0;
                let edge = x == 0 || x == 15 || y == 0 || y == 15;
                let inner = x == 2 || x == 13 || y == 2 || y == 13;
                let c = if edge { [104, 72, 38] } else if inner { [136, 98, 52] } else { [170, 126, 68] };
                p.put(x, y, shade(c, n));
            }
        }
    }
    {
        let mut p = Painter { buf: &mut buf, tile: t::CHEST_FRONT };
        for y in 0..TILE {
            for x in 0..TILE {
                let n = (p.noise(x, y, 362) - 0.5) * 14.0;
                let lid = y == 5 || y == 6; // dark seam between lid and base
                let edge = x == 0 || x == 15 || y == 0 || y == 15;
                let seam = x % 4 == 0 && !lid;
                let c = if edge { [104, 72, 38] } else if lid { [92, 64, 34] } else if seam { [126, 90, 48] } else { [166, 122, 64] };
                p.put(x, y, shade(c, n));
            }
        }
        // iron latch straddling the lid seam
        for y in 4..11 {
            for x in 6..10 {
                let c = if x == 6 || x == 9 || y == 4 || y == 10 { [150, 152, 158, 255] } else { [206, 208, 214, 255] };
                p.put(x, y, c);
            }
        }
        p.put(7, 8, [64, 66, 72, 255]);
        p.put(8, 8, [64, 66, 72, 255]);
    }
    // 129 farmland top: dark tilled soil with furrows
    {
        let mut p = Painter { buf: &mut buf, tile: t::FARMLAND_TOP };
        for y in 0..TILE {
            for x in 0..TILE {
                let n = (p.noise(x, y, 363) - 0.5) * 12.0;
                let furrow = x % 4 == 1;
                let ridge = x % 4 == 3;
                let c = if furrow { [70, 46, 28] } else if ridge { [118, 84, 52] } else { [96, 66, 40] };
                p.put(x, y, shade(c, n));
            }
        }
    }
    // 130 mossy cobblestone: cobble cells with green moss creeping over the mortar
    {
        let mut p = Painter { buf: &mut buf, tile: t::MOSSY_COBBLE };
        for y in 0..TILE {
            for x in 0..TILE {
                let row = y / 4;
                let xo = if row % 2 == 0 { x } else { (x + 3) % 16 };
                let cell = 96.0 + frand(hash2((xo / 4) as i32, row as i32, 364)) * 34.0;
                let mortar = xo % 4 == 0 || y % 4 == 0;
                let moss = p.noise(x / 2, y / 2, 365) > 0.52;
                let n = (p.noise(x, y, 366) - 0.5) * 14.0;
                let c = if moss {
                    if mortar { [58u8, 92, 44] } else { [78u8, 118, 58] }
                } else if mortar {
                    [(cell * 0.65) as u8, (cell * 0.65) as u8, (cell * 0.67) as u8]
                } else {
                    [cell as u8, cell as u8, (cell + 2.0) as u8]
                };
                p.put(x, y, shade(c, n));
            }
        }
    }
    // 131 monster spawner: dark iron cage with a glowing ember in the middle
    {
        let mut p = Painter { buf: &mut buf, tile: t::SPAWNER };
        for y in 0..TILE {
            for x in 0..TILE {
                let frame = x < 2 || x > 13 || y < 2 || y > 13;
                let bar = x % 4 == 2 || y % 4 == 2;
                let n = (p.noise(x, y, 367) - 0.5) * 10.0;
                let c = if frame { [46, 52, 62] } else if bar { [86, 96, 112] } else { [22, 26, 34] };
                p.put(x, y, shade(c, n));
            }
        }
        // ember: orange glow in the centre behind the bars, kept dim
        for y in 5..11 {
            for x in 5..11 {
                let d = ((x as f32 - 7.5).powi(2) + (y as f32 - 7.5).powi(2)).sqrt();
                if d < 2.6 && !(x % 4 == 2 || y % 4 == 2) {
                    let c = if d < 1.3 { [255, 170, 70, 255] } else { [196, 92, 34, 255] };
                    p.put(x, y, c);
                }
            }
        }
    }
    // 132 bone (item icon)
    {
        let mut p = Painter { buf: &mut buf, tile: t::BONE };
        p.clear();
        for i in 0..8usize {
            let (x, y) = (3 + i, 12 - i);
            p.put(x, y, [232, 232, 222, 255]);
            p.put(x + 1, y, [212, 212, 202, 255]);
            p.put(x + 1, y - 1, [236, 236, 228, 255]);
        }
        for (x, y) in [(2, 12), (3, 12), (2, 11), (3, 13), (12, 3), (11, 3), (12, 4), (12, 2), (4, 12), (11, 4)] {
            p.put(x, y, [240, 240, 232, 255]);
        }
    }
    // 133 string (item icon): a wavy white thread
    {
        let mut p = Painter { buf: &mut buf, tile: t::STRING };
        p.clear();
        for x in 0..14usize {
            let y = 7.5 + (x as f32 * 0.8).sin() * 3.4;
            let yi = y.round() as usize;
            p.put(x + 1, yi.clamp(1, 14), [232, 232, 238, 255]);
            p.put(x + 1, (yi + 1).clamp(1, 14), [204, 204, 212, 255]);
        }
    }
    // 134/135 skeleton skin & face
    {
        let mut p = Painter { buf: &mut buf, tile: t::SKELETON_SKIN };
        p.fill_noise([208, 208, 198], 14.0, 370);
        for y in 0..TILE {
            if y % 4 == 1 {
                for x in 0..TILE {
                    let c = [176, 176, 166, 255];
                    p.put(x, y, c);
                }
            }
        }
    }
    {
        let mut p = Painter { buf: &mut buf, tile: t::SKELETON_FACE };
        p.fill_noise([212, 212, 202], 12.0, 371);
        for y in 5..8 {
            for x in 2..5 {
                p.put(x, y, [22, 22, 26, 255]);
            }
            for x in 10..13 {
                p.put(x, y, [22, 22, 26, 255]);
            }
        }
        p.put(7, 9, [70, 70, 70, 255]);
        p.put(8, 9, [70, 70, 70, 255]);
        for x in 4..12 {
            if (x - 4) % 2 == 0 {
                p.put(x, 11, [24, 24, 28, 255]);
                p.put(x, 12, [24, 24, 28, 255]);
            }
        }
    }
    // 136/137 spider skin & face
    {
        let mut p = Painter { buf: &mut buf, tile: t::SPIDER_SKIN };
        p.fill_noise([62, 52, 64], 18.0, 372);
        for y in 0..TILE {
            for x in 0..TILE {
                if x % 5 == 2 {
                    p.put(x, y, shade([44, 36, 46], (p.noise(x, y, 373) - 0.5) * 12.0));
                }
            }
        }
    }
    {
        let mut p = Painter { buf: &mut buf, tile: t::SPIDER_FACE };
        p.fill_noise([56, 46, 58], 14.0, 374);
        // four red eyes: two large, two small
        for (x0, y0, w, h) in [(2usize, 5usize, 3usize, 3usize), (11, 5, 3, 3), (6, 4, 2, 2), (9, 4, 2, 2)] {
            for y in y0..y0 + h {
                for x in x0..x0 + w {
                    p.put(x, y, [216, 52, 40, 255]);
                }
            }
            p.put(x0, y0, [255, 116, 64, 255]);
        }
        for (x, y) in [(6, 10), (7, 11), (8, 11), (9, 10), (5, 12), (10, 12)] {
            p.put(x, y, [20, 16, 22, 255]);
        }
    }
    // 138/139 creeper skin (mottled green) & iconic face
    {
        let mut p = Painter { buf: &mut buf, tile: t::CREEPER_SKIN };
        for y in 0..TILE {
            for x in 0..TILE {
                let cl = p.h(x / 2, y / 2, 375) % 100;
                let c = if cl < 30 { [56u8, 122, 50] } else if cl < 72 { [72u8, 150, 64] } else { [94u8, 172, 80] };
                p.put(x, y, shade(c, (p.noise(x, y, 376) - 0.5) * 10.0));
            }
        }
    }
    {
        let mut p = Painter { buf: &mut buf, tile: t::CREEPER_FACE };
        for y in 0..TILE {
            for x in 0..TILE {
                let cl = p.h(x / 2, y / 2, 377) % 100;
                let c = if cl < 30 { [56u8, 122, 50] } else if cl < 72 { [72u8, 150, 64] } else { [94u8, 172, 80] };
                p.put(x, y, shade(c, (p.noise(x, y, 378) - 0.5) * 10.0));
            }
        }
        let dark = [14, 22, 16, 255];
        for y in 4..8 {
            for x in 2..6 {
                p.put(x, y, dark);
            }
            for x in 10..14 {
                p.put(x, y, dark);
            }
        }
        for y in 8..10 {
            for x in 6..10 {
                p.put(x, y, dark);
            }
        }
        for y in 10..12 {
            for x in 4..12 {
                p.put(x, y, dark);
            }
        }
        for y in 12..15 {
            for x in 4..6 {
                p.put(x, y, dark);
            }
            for x in 10..12 {
                p.put(x, y, dark);
            }
        }
    }
    // 140 stalagmite (floor spike, rises from the bottom) / 141 stalactite (hangs from the top)
    for (tile, hanging) in [(t::STALAGMITE, false), (t::STALACTITE, true)] {
        let mut p = Painter { buf: &mut buf, tile };
        p.clear();
        for y in 0..TILE {
            // v = 0 at the base (tile bottom or ceiling top depending on `hanging`), 1 at the tip
            let dy = if hanging { y } else { 15 - y };
            let v = dy as f32 / 15.0;
            let half = ((1.0 - v) * 3.2).round() as i32; // 3 px half-width at base, 0 at the tip
            if half <= 0 && v > 0.93 {
                continue;
            }
            let cx = 8i32;
            for x in (cx - half)..(cx + half + 1) {
                if x < 0 || x > 15 {
                    continue;
                }
                let c = if x < cx {
                    [150, 148, 146]
                } else if x > cx {
                    [84, 82, 84]
                } else {
                    [116, 114, 114]
                };
                p.put(x as usize, y, shade(c, (p.noise(x as usize, y, 380) - 0.5) * 14.0));
            }
        }
    }
    // 142 glow mushroom (teal bioluminescent cap) / 143 cave mushroom (red-brown)
    {
        let mut p = Painter { buf: &mut buf, tile: t::GLOW_MUSHROOM };
        p.clear();
        for y in 9..16 {
            p.put(7, y, [176, 212, 214, 255]);
            p.put(8, y, [150, 190, 196, 255]);
        }
        for y in 5..10 {
            let half = if y <= 6 { 2 } else if y <= 8 { 4 } else { 3 };
            for x in (8 - half)..(8 + half) {
                let d = ((x as f32 - 7.5).powi(2) + (y as f32 - 8.0).powi(2)).sqrt();
                let c = if d < 2.2 {
                    [206, 255, 246, 255]
                } else if d < 4.0 {
                    [112, 236, 220, 255]
                } else {
                    [58, 164, 156, 255]
                };
                p.put(x, y, c);
            }
        }
        // glow spots under the cap
        for x in [5usize, 8, 11] {
            p.put(x, 10, [150, 250, 236, 255]);
        }
    }
    {
        let mut p = Painter { buf: &mut buf, tile: t::CAVE_MUSHROOM };
        p.clear();
        for y in 11..16 {
            p.put(7, y, [222, 206, 176, 255]);
            p.put(8, y, [196, 180, 152, 255]);
        }
        for y in 7..11 {
            let half = if y <= 8 { 2 } else { 4 };
            for x in (8 - half)..(8 + half) {
                let c = if p.h(x, y, 381) % 5 == 0 { [232u8, 214, 184] } else { [158u8, 66, 48] };
                p.put(x, y, shade(c, (p.noise(x, y, 382) - 0.5) * 10.0));
            }
        }
    }
    // 144 cave moss: low green tufts
    {
        let mut p = Painter { buf: &mut buf, tile: t::CAVE_MOSS };
        p.clear();
        for x in 0..TILE {
            let h = 3 + (p.h(x, 0, 383) % 8) as usize;
            let lean = if x % 4 == 1 && x < 14 { 1 } else { 0 };
            for y in (TILE - h)..TILE {
                let c = if y == TILE - h { [96, 150, 76] } else if (x + y) % 3 == 0 { [56, 102, 52] } else { [72, 124, 60] };
                p.put(x + lean, y, shade(c, (p.noise(x, y, 384) - 0.5) * 12.0));
            }
        }
    }
    // 145 bat skin
    {
        let mut p = Painter { buf: &mut buf, tile: t::BAT_SKIN };
        p.fill_noise([62, 50, 56], 18.0, 385);
        for y in (0..TILE).step_by(4) {
            for x in 0..TILE {
                if (x + y) % 3 != 0 {
                    let c = shade([48, 38, 44], (p.noise(x, y, 386) - 0.5) * 10.0);
                    p.put(x, y, c);
                }
            }
        }
    }
    // 146 torch: wooden stick with a bright flame tip (cross sprite)
    {
        let mut p = Painter { buf: &mut buf, tile: t::TORCH };
        p.clear();
        for y in 7..16 {
            p.put(7, y, [136, 98, 54, 255]);
            p.put(8, y, [168, 126, 72, 255]);
        }
        // flame: hot core, orange edges, a few embers around the tip
        for y in 2..8 {
            let half = if y == 2 { 0 } else if y <= 5 { 1 } else { 2 };
            for x in (8 - half - 1)..(8 + half) {
                let edge = x == 7 - half || x == 7 + half;
                let c = if y <= 3 { [255, 236, 150, 255] } else if !edge { [255, 206, 96, 255] } else { [255, 138, 42, 255] };
                p.put(x, y, c);
            }
        }
        p.put(6, 1, [255, 170, 60, 255]);
        p.put(10, 3, [255, 170, 60, 255]);
    }
    // 147 lava: bright molten crust with darker cooled veins and glowing cracks
    {
        let mut p = Painter { buf: &mut buf, tile: t::LAVA };
        for y in 0..TILE {
            for x in 0..TILE {
                // low-frequency blobs of hot and cooler lava
                let blob = p.noise(x / 2, y / 2, 901) * 0.65 + p.noise(x, y, 902) * 0.35;
                let vein = ((x + y * 2) % 11 == 0) || ((x * 3 + y) % 13 == 0);
                let c = if blob > 0.78 {
                    [255, 226, 96]
                } else if blob > 0.52 {
                    [246, 152, 38]
                } else if blob > 0.30 {
                    [210, 84, 22]
                } else {
                    [126, 34, 14]
                };
                let c = if vein && blob <= 0.52 { [86, 22, 10] } else { c };
                p.put(x, y, shade(c, (p.noise(x, y, 903) - 0.5) * 16.0));
            }
        }
    }
    // 148 redstone ore: grey stone with glowing red flecks
    {
        let mut p = Painter { buf: &mut buf, tile: t::REDSTONE_ORE };
        for y in 0..TILE {
            for x in 0..TILE {
                let n = p.noise(x, y, 101);
                let n2 = p.noise(x / 2, y / 2, 102);
                let v = n * 0.55 + n2 * 0.45;
                let base = if v > 0.62 { [132, 132, 136] } else if v > 0.4 { [116, 116, 120] } else { [98, 98, 102] };
                let fleck = p.noise(x, y, 103) > 0.80 && p.noise(x / 2, y / 2, 104) > 0.45;
                let c = if fleck { [206, 38, 32] } else { base };
                p.put(x, y, shade(c, (p.noise(x, y, 105) - 0.5) * 16.0));
            }
        }
        // a few bright crystal cores
        for (cx, cy) in [(3usize, 4usize), (9, 6), (6, 11), (12, 12)] {
            p.put(cx, cy, [255, 96, 70, 255]);
            p.put(cx + 1, cy, [236, 60, 44, 255]);
            p.put(cx, cy + 1, [190, 34, 28, 255]);
        }
    }
    // 149 redstone dust wire: cross-shaped bright red line (cross sprite)
    {
        let mut p = Painter { buf: &mut buf, tile: t::REDSTONE_WIRE };
        p.clear();
        for i in 2..14 {
            let c = if i % 3 == 0 { [232, 52, 40, 255] } else { [168, 26, 22, 255] };
            p.put(i, 7, c);
            p.put(i, 8, c);
            p.put(7, i, c);
            p.put(8, i, c);
        }
        for (x, y) in [(7usize, 7usize), (8, 8), (7, 8), (8, 7)] {
            p.put(x, y, [255, 96, 74, 255]);
        }
    }
    // 150 redstone torch: wooden stick with a glowing red head (cross sprite)
    {
        let mut p = Painter { buf: &mut buf, tile: t::REDSTONE_TORCH };
        p.clear();
        for y in 7..16 {
            p.put(7, y, [120, 86, 48, 255]);
            p.put(8, y, [152, 112, 66, 255]);
        }
        for y in 3..7 {
            for x in 6..10 {
                if (x == 6 || x == 9) && (y == 3 || y == 6) {
                    continue;
                }
                let c = if y <= 4 && (7..9).contains(&x) { [255, 132, 98, 255] } else { [212, 44, 34, 255] };
                p.put(x, y, c);
            }
        }
    }
    // 151 lever: stone base with a red-tipped stick leaning to one side (cross sprite)
    {
        let mut p = Painter { buf: &mut buf, tile: t::LEVER };
        p.clear();
        for y in 11..14 {
            for x in 5..11 {
                let c = if (x + y) % 2 == 0 { [118, 118, 122, 255] } else { [96, 96, 100, 255] };
                p.put(x, y, c);
            }
        }
        for i in 0..7 {
            p.put(7 + i / 3, 11 - i, if i > 4 { [220, 46, 36, 255] } else { [148, 108, 62, 255] });
        }
    }
    // 152/153 redstone lamp: dark frame with a glowing grid; off is dim, on is bright yellow
    for (tile, on) in [(t::REDSTONE_LAMP_OFF, false), (t::REDSTONE_LAMP_ON, true)] {
        let mut p = Painter { buf: &mut buf, tile };
        for y in 0..TILE {
            for x in 0..TILE {
                let border = x < 2 || y < 2 || x > 13 || y > 13;
                let grid = x % 4 == 0 || y % 4 == 0;
                let n = (p.noise(x, y, 120) - 0.5) * 12.0;
                let c = if border {
                    if on { [150, 96, 44] } else { [92, 66, 42] }
                } else if grid {
                    if on { [206, 132, 48] } else { [70, 48, 32] }
                } else if on {
                    let d = ((x as f32 - 7.5).powi(2) + (y as f32 - 7.5).powi(2)).sqrt();
                    if d < 3.0 { [255, 246, 178] } else if d < 5.0 { [255, 214, 96] } else { [250, 170, 52] }
                } else {
                    [116, 78, 46]
                };
                p.put(x, y, shade(c, n));
            }
        }
    }
    // 154 closed door: wooden panel with dark frame, hinges and a handle
    {
        let mut p = Painter { buf: &mut buf, tile: t::DOOR_CLOSED };
        for y in 0..TILE {
            for x in 0..TILE {
                let frame = x < 2 || x > 13 || y < 2 || y > 13;
                let seam = x == 8 || y == 8;
                let n = (p.noise(x, y, 130) - 0.5) * 12.0;
                let c = if frame {
                    [92, 64, 36]
                } else if seam {
                    [116, 82, 46]
                } else {
                    [158, 118, 68]
                };
                p.put(x, y, shade(c, n));
            }
        }
        for y in 5..8 {
            p.put(11, y, [56, 44, 34, 255]);
        }
        p.put(12, 6, [56, 44, 34, 255]);
    }
    // 155 open door: slim ajar wooden panel (cross sprite, transparent around)
    {
        let mut p = Painter { buf: &mut buf, tile: t::DOOR_OPEN };
        p.clear();
        for y in 1..15 {
            for x in 5..11 {
                let frame = x == 5 || x == 10 || y == 1 || y == 14;
                let seam = y == 7;
                let c = if frame { [92, 64, 36, 255] } else if seam { [116, 82, 46, 255] } else { [166, 126, 74, 255] };
                p.put(x, y, c);
            }
        }
        // window gap
        for y in 3..6 {
            for x in 7..9 {
                p.put(x, y, [0, 0, 0, 0]);
            }
        }
    }
    // 156 redstone dust item: small pile of glowing red powder
    {
        let mut p = Painter { buf: &mut buf, tile: t::REDSTONE_DUST };
        p.clear();
        for y in 8..13 {
            let half = (13 - y) / 2 + 1;
            for x in (8 - half)..(8 + half) {
                let c = if y >= 11 { [148, 28, 24, 255] } else if (x + y) % 2 == 0 { [232, 56, 44, 255] } else { [200, 40, 32, 255] };
                p.put(x, y, c);
            }
        }
    }
    // 157 netherrack: dark red porous stone
    {
        let mut p = Painter { buf: &mut buf, tile: t::NETHERRACK };
        for y in 0..TILE {
            for x in 0..TILE {
                let v = p.noise(x / 2, y / 2, 140) * 0.6 + p.noise(x, y, 141) * 0.4;
                let c = if v > 0.68 { [132, 58, 54] } else if v > 0.42 { [108, 44, 42] } else { [82, 32, 32] };
                p.put(x, y, shade(c, (p.noise(x, y, 142) - 0.5) * 14.0));
            }
        }
    }
    // 158 soul sand: brown with dark face-like hollows
    {
        let mut p = Painter { buf: &mut buf, tile: t::SOUL_SAND };
        for y in 0..TILE {
            for x in 0..TILE {
                let v = p.noise(x / 2, y / 2, 143) * 0.65 + p.noise(x, y, 144) * 0.35;
                let hollow = (x == 4 || x == 5) && (y == 6 || y == 10) || (x == 10 || x == 11) && (y == 6 || y == 10) || ((x == 7 || x == 8) && y >= 5 && y <= 11 && p.noise(x, y, 145) > 0.5);
                let c = if hollow || v < 0.28 { [54, 38, 28] } else if v > 0.68 { [122, 92, 66] } else { [92, 68, 48] };
                p.put(x, y, shade(c, (p.noise(x, y, 146) - 0.5) * 12.0));
            }
        }
    }
    // 159 glowstone: bright yellow crystalline chunks
    {
        let mut p = Painter { buf: &mut buf, tile: t::GLOWSTONE };
        for y in 0..TILE {
            for x in 0..TILE {
                let v = p.noise(x / 2, y / 2, 147) * 0.7 + p.noise(x, y, 148) * 0.3;
                let c = if v > 0.76 { [255, 240, 170] } else if v > 0.55 { [248, 208, 104] } else if v > 0.34 { [214, 160, 66] } else { [150, 104, 42] };
                p.put(x, y, shade(c, (p.noise(x, y, 149) - 0.5) * 14.0));
            }
        }
    }
    // 160 nether brick: dark maroon bricks
    {
        let mut p = Painter { buf: &mut buf, tile: t::NETHER_BRICK };
        for y in 0..TILE {
            for x in 0..TILE {
                let row = y / 4;
                let off = if row % 2 == 0 { 0 } else { 4 };
                let mortar = y % 4 == 3 || (x + off) % 8 == 7;
                let n = (p.noise(x, y, 150) - 0.5) * 12.0;
                let c = if mortar { [30, 14, 18] } else if p.noise(x / 2, y / 2, 151) > 0.6 { [62, 28, 34] } else { [50, 22, 28] };
                p.put(x, y, shade(c, n));
            }
        }
    }
    // 161 nether quartz ore: netherrack with white crystal specks
    {
        let mut p = Painter { buf: &mut buf, tile: t::NETHER_QUARTZ_ORE };
        for y in 0..TILE {
            for x in 0..TILE {
                let v = p.noise(x / 2, y / 2, 152) * 0.6 + p.noise(x, y, 153) * 0.4;
                let base = if v > 0.6 { [118, 50, 46] } else { [90, 36, 34] };
                let speck = p.noise(x, y, 154) > 0.82 && p.noise(x / 2, y / 2, 155) > 0.4;
                let c = if speck { [238, 232, 220] } else { base };
                p.put(x, y, shade(c, (p.noise(x, y, 156) - 0.5) * 12.0));
            }
        }
    }
    // 162 nether portal field: swirling purple energy (cross sprite)
    {
        let mut p = Painter { buf: &mut buf, tile: t::NETHER_PORTAL };
        p.clear();
        for y in 0..TILE {
            for x in 0..TILE {
                let swirl = ((x as f32 * 0.5).sin() + (y as f32 * 0.6).cos() + ((x + y) as f32 * 0.25).sin()) * 0.33 + 0.5;
                let c = if swirl > 0.68 { [224, 156, 255, 235] } else if swirl > 0.44 { [166, 84, 228, 220] } else { [104, 40, 168, 205] };
                p.put(x, y, c);
            }
        }
    }
    // 163 quartz item: small white crystal shard
    {
        let mut p = Painter { buf: &mut buf, tile: t::QUARTZ };
        p.clear();
        for i in 0..7 {
            let y = 3 + i;
            let w = if i == 0 || i == 6 { 1 } else { 2 };
            for x in (8 - w + i / 4)..(8 + w - 1 + i / 4) {
                let c = if (x + y) % 3 == 0 { [248, 244, 236, 255] } else { [214, 208, 198, 255] };
                p.put(x, y, c);
            }
        }
    }
    // 164 portal igniter: steel striker with a red spark
    {
        let mut p = Painter { buf: &mut buf, tile: t::IGNITER };
        p.clear();
        // flint plate
        for y in 6..11 {
            for x in 3..8 {
                if (x + y) % 4 != 0 {
                    p.put(x, y, [64, 60, 64, 255]);
                }
            }
        }
        // steel arm
        for i in 0..8 {
            p.put(8 + i / 2, 5 + i, if i % 2 == 0 { [176, 180, 188, 255] } else { [136, 140, 148, 255] });
        }
        // spark
        for (x, y) in [(13usize, 4usize), (12, 3), (14, 3), (13, 2), (14, 4)] {
            p.put(x, y, [255, 196, 70, 255]);
        }
    }
    // 165-168 piglin and wither skeleton skins/faces
    {
        let mut p = Painter { buf: &mut buf, tile: t::PIGLIN_SKIN };
        for y in 0..TILE {
            for x in 0..TILE {
                let c = if p.noise(x, y, 170) > 0.6 { [214, 148, 136] } else { [196, 128, 116] };
                p.put(x, y, shade(c, (p.noise(x, y, 171) - 0.5) * 10.0));
            }
        }
        p.tile = t::PIGLIN_FACE;
        for y in 0..TILE {
            for x in 0..TILE {
                p.put(x, y, shade([198, 132, 120], (p.noise(x, y, 172) - 0.5) * 8.0));
            }
        }
        // eyes, snout, tusks
        for x in [4usize, 5] { p.put(x, 5, [30, 24, 24, 255]); p.put(x, 6, [30, 24, 24, 255]); }
        for x in [10usize, 11] { p.put(x, 5, [30, 24, 24, 255]); p.put(x, 6, [30, 24, 24, 255]); }
        for y in 8..12 { for x in 6..10 { p.put(x, y, [150, 88, 82, 255]); } }
        p.put(6, 9, [60, 34, 32, 255]); p.put(9, 9, [60, 34, 32, 255]);
        p.put(5, 12, [244, 236, 220, 255]); p.put(10, 12, [244, 236, 220, 255]);
    }
    {
        let mut w = Painter { buf: &mut buf, tile: t::WITHER_SKIN };
        for y in 0..TILE {
            for x in 0..TILE {
                let c = if w.noise(x, y, 173) > 0.66 { [38, 38, 42] } else { [26, 26, 30] };
                w.put(x, y, shade(c, (w.noise(x, y, 174) - 0.5) * 8.0));
            }
        }
        w.tile = t::WITHER_FACE;
        for y in 0..TILE {
            for x in 0..TILE {
                w.put(x, y, shade([28, 28, 32], (w.noise(x, y, 175) - 0.5) * 8.0));
            }
        }
        for x in [4usize, 5, 10, 11] {
            w.put(x, 5, [220, 220, 224, 255]);
            w.put(x, 6, [220, 220, 224, 255]);
        }
        for x in 5..11 { w.put(x, 10, [16, 16, 18, 255]); }
    }
    // 169/170 piston base: iron-bound wooden plate with cobble framing; sticky has a slime rim
    for (tile, sticky) in [(t::PISTON, false), (t::STICKY_PISTON, true)] {
        let mut p = Painter { buf: &mut buf, tile };
        for y in 0..TILE {
            for x in 0..TILE {
                let border = x < 2 || y < 2 || x > 13 || y > 13;
                let frame = x < 5 || y < 5 || x > 10 || y > 10;
                let n = (p.noise(x, y, 180) - 0.5) * 12.0;
                let c = if sticky && border {
                    [96, 168, 78]
                } else if border {
                    [104, 104, 110]
                } else if frame {
                    [132, 132, 138]
                } else if (x + y) % 5 == 0 {
                    [150, 112, 64]
                } else {
                    [176, 136, 84]
                };
                p.put(x, y, shade(c, n));
            }
        }
        // center iron stud
        for y in 7..9 {
            for x in 7..9 {
                p.put(x, y, [196, 198, 204, 255]);
            }
        }
    }
    // 171 piston head: flat plate face with a wooden center
    {
        let mut p = Painter { buf: &mut buf, tile: t::PISTON_HEAD };
        for y in 0..TILE {
            for x in 0..TILE {
                let rim = x < 3 || y < 3 || x > 12 || y > 12;
                let n = (p.noise(x, y, 181) - 0.5) * 12.0;
                let c = if rim { [150, 152, 158] } else if x < 6 || y < 6 || x > 9 || y > 9 { [112, 112, 118] } else { [166, 126, 76] };
                p.put(x, y, shade(c, n));
            }
        }
    }
    // 172/173 pressure plate: flat wooden slab outline; lit version has a red core
    for (tile, on) in [(t::PRESSURE_PLATE_OFF, false), (t::PRESSURE_PLATE_ON, true)] {
        let mut p = Painter { buf: &mut buf, tile };
        p.clear();
        for y in 5..11 {
            for x in 2..14 {
                let edge = y == 5 || y == 10 || x == 2 || x == 13;
                let c = if on && !edge {
                    if (x + y) % 3 == 0 { [232, 70, 54, 255] } else { [156, 40, 34, 255] }
                } else if edge {
                    [96, 68, 38, 255]
                } else {
                    [146, 108, 64, 255]
                };
                p.put(x, y, c);
            }
        }
    }
    // 174/175 repeater: small stone slab with redstone torches / glowing output
    for (tile, on) in [(t::REPEATER_OFF, false), (t::REPEATER_ON, true)] {
        let mut p = Painter { buf: &mut buf, tile };
        p.clear();
        for y in 5..12 {
            for x in 2..14 {
                let edge = y == 5 || y == 11 || x == 2 || x == 13;
                let c = if edge {
                    [104, 104, 110, 255]
                } else {
                    [150, 150, 156, 255]
                };
                p.put(x, y, c);
            }
        }
        let core = if on { [255, 96, 66, 255] } else { [120, 34, 30, 255] };
        for (x, y) in [(4usize, 7usize), (5, 7), (4, 8), (5, 8)] {
            p.put(x, y, core);
        }
        for (x, y) in [(10usize, 8usize), (11, 8), (10, 9), (11, 9)] {
            p.put(x, y, if on { [255, 190, 96, 255] } else { [90, 28, 24, 255] });
        }
        // red trace
        for x in 6..10 {
            p.put(x, 8, [168, 28, 24, 255]);
        }
    }
    // 176 fire: animated-looking cross sprite of orange/yellow flames
    {
        let mut p = Painter { buf: &mut buf, tile: t::FIRE };
        p.clear();
        for y in 0..TILE {
            for x in 0..TILE {
                let w = (x as f32 - 7.5).abs();
                // tapering flame silhouette from a wide base to narrow tips
                let height = 15.0 - (p.noise(x / 2, 0, 200) * 6.0).round();
                let in_flame = (y as f32) <= height && w <= (y as f32 * 0.22 + 1.2);
                let hole = p.noise(x, y, 201) > 0.62 && y < 10;
                if in_flame && !hole {
                    let c = if y < 4 {
                        [255, 244, 170, 255]
                    } else if y < 9 {
                        [255, 196, 70, 255]
                    } else if y < 13 {
                        [255, 134, 42, 255]
                    } else {
                        [206, 66, 26, 255]
                    };
                    p.put(x, y, c);
                }
            }
        }
    }
    // 177-179 buckets: iron bucket, water-filled and lava-filled
    for (tile, fill) in [(t::BUCKET, None), (t::WATER_BUCKET, Some([48, 108, 206, 255])), (t::LAVA_BUCKET, Some([246, 142, 36, 255]))] {
        let mut p = Painter { buf: &mut buf, tile };
        p.clear();
        for y in 4..14 {
            let inset = if y < 6 { 2 } else if y < 12 { 1 } else { 2 };
            for x in (2 + inset)..(14 - inset) {
                let edge = x == 2 + inset || x == 13 - inset || y == 13;
                let c = if edge {
                    [116, 120, 128, 255]
                } else if y == 4 {
                    [196, 200, 208, 255]
                } else if let Some(f) = fill {
                    if y < 8 {
                        if (x + y) % 3 == 0 { [255, 255, 255, 180] } else { f }
                    } else {
                        f
                    }
                } else {
                    [154, 158, 166, 255]
                };
                p.put(x, y, c);
            }
        }
        // handle arc
        for x in 3..13 {
            p.put(x, 3, [168, 172, 180, 255]);
        }
        for y in 4..7 {
            p.put(3, y, [168, 172, 180, 255]);
            p.put(12, y, [168, 172, 180, 255]);
        }
    }
    // 180/181 TNT: bundle of red dynamite sticks with a pale band; armed is hotter/brighter
    for (tile, armed) in [(t::TNT, false), (t::TNT_ARMED, true)] {
        let mut p = Painter { buf: &mut buf, tile };
        for y in 0..TILE {
            for x in 0..TILE {
                let stick = x % 4;
                let seam = stick == 3;
                let band = (5..=9).contains(&y);
                let n = (p.noise(x, y, 210) - 0.5) * 14.0;
                let c = if band {
                    if armed { [255, 244, 210] } else { [226, 216, 196] }
                } else if seam {
                    [92, 26, 24]
                } else if armed && (x + y) % 3 == 0 {
                    [255, 122, 70]
                } else if armed {
                    [226, 66, 48]
                } else {
                    [182, 42, 36]
                };
                p.put(x, y, shade(c, n));
            }
        }
        // fuse stub on top
        for x in 7..9 {
            for y in 0..3 {
                p.put(x, y, if armed { [255, 210, 110, 255] } else { [210, 190, 150, 255] });
            }
        }
    }
    // 182/183 observer: dark casing with a red eye; lit variant has a glowing red eye
    for (tile, lit) in [(t::OBSERVER, false), (t::OBSERVER_ON, true)] {
        let mut p = Painter { buf: &mut buf, tile };
        for y in 0..TILE {
            for x in 0..TILE {
                let border = x < 2 || y < 2 || x > 13 || y > 13;
                let n = (p.noise(x, y, 211) - 0.5) * 10.0;
                let c = if border {
                    [58, 60, 66]
                } else if p.noise(x / 2, y / 2, 212) > 0.55 {
                    [76, 78, 86]
                } else {
                    [66, 68, 74]
                };
                p.put(x, y, shade(c, n));
            }
        }
        // eye (center) and direction chevron
        for y in 5..11 {
            for x in 5..11 {
                let d = ((x as f32 - 7.5).powi(2) + (y as f32 - 7.5).powi(2)).sqrt();
                if d <= 2.6 {
                    let c = if lit {
                        if d < 1.2 { [255, 220, 190, 255] } else { [255, 70, 54, 255] }
                    } else if d < 1.2 {
                        [60, 18, 16, 255]
                    } else {
                        [150, 36, 30, 255]
                    };
                    p.put(x, y, c);
                }
            }
        }
        for x in 3..6 {
            let h = 3 - x;
            if h >= 0 {
                p.put(x, 7 - h, [120, 122, 130, 255]);
                p.put(x, 8 + h, [120, 122, 130, 255]);
            }
        }
    }
    // 184 bow: curved wooden bow with a taut string
    {
        let mut p = Painter { buf: &mut buf, tile: t::BOW };
        p.clear();
        for i in 0..12 {
            let x = 4.0 + (i as f32 * 0.24).sin() * 5.0;
            let y = 2 + i as usize;
            let xi = x as usize;
            p.put(xi, y, if i % 3 == 0 { [168, 126, 72, 255] } else { [146, 104, 58, 255] });
            p.put(xi + 1, y, [110, 78, 42, 255]);
        }
        for y in 2..14 {
            p.put(4, y, [226, 226, 232, 255]);
        }
    }
    // 185 arrow: shaft with a stone tip and fletching
    {
        let mut p = Painter { buf: &mut buf, tile: t::ARROW };
        p.clear();
        for i in 0..11 {
            p.put(3 + i, 11 - i, if i % 2 == 0 { [156, 120, 70, 255] } else { [132, 98, 56, 255] });
        }
        for (x, y) in [(14usize, 2usize), (14, 1), (13, 1), (14, 0)] {
            p.put(x, y, [176, 178, 186, 255]);
        }
        for (x, y) in [(3usize, 12usize), (2, 13), (4, 13), (3, 13)] {
            p.put(x, y, [232, 232, 236, 255]);
        }
    }
    // 186..197 armor icons: tier colors (wool, iron, diamond) x helmet/chest/legs/boots
    let armor_colors: [[u8; 3]; 3] = [[226, 220, 208], [196, 200, 208], [88, 214, 208]];
    for tier in 0..3usize {
        for kind in 0..4usize {
            let tile = t::ARMOR_BASE + (tier * 4 + kind) as u8;
            let base = armor_colors[tier];
            let mut p = Painter { buf: &mut buf, tile };
            p.clear();
            for y in 0..TILE {
                for x in 0..TILE {
                    let inside = match kind {
                        0 => (3..=12).contains(&x) && (2..=11).contains(&y) && !((6..=9).contains(&x) && y >= 7),
                        1 => (2..=13).contains(&x) && (3..=13).contains(&y) && !((7..=8).contains(&x) && y < 4),
                        2 => (4..=11).contains(&x) && (2..=14).contains(&y) && !((7..=8).contains(&x) && y >= 6),
                        _ => (6..=13).contains(&y) && ((2..=6).contains(&x) || (9..=13).contains(&x)),
                    };
                    if inside {
                        let edge = x == 2 || x == 13 || y == 2 || y == 14 || x == 3 || x == 12;
                        let c = if edge {
                            [base[0] / 2 + 40, base[1] / 2 + 40, base[2] / 2 + 40, 255]
                        } else if tier == 2 && (x + y) % 5 == 0 {
                            [190, 252, 246, 255]
                        } else {
                            [base[0], base[1], base[2], 255]
                        };
                        p.put(x, y, c);
                    }
                }
            }
        }
    }
    // 198 bamboo: green segmented stalk cross-sprite with small leaves
    {
        let mut p = Painter { buf: &mut buf, tile: t::BAMBOO };
        p.clear();
        for y in 0..TILE {
            let seg = y % 5 == 0;
            for x in 7..9 {
                p.put(x, y, if seg { [150, 196, 104, 255] } else if x == 7 { [104, 168, 74, 255] } else { [126, 188, 86, 255] });
            }
        }
        for (x, y) in [(9usize, 4usize), (10, 3), (5, 7), (6, 8), (9, 11), (10, 10), (5, 2), (4, 3)] {
            p.put(x, y, [88, 158, 66, 255]);
        }
    }
    // 199 mud: dark wet brown mottled surface
    {
        let mut p = Painter { buf: &mut buf, tile: t::MUD };
        for y in 0..TILE {
            for x in 0..TILE {
                let v = p.noise(x / 2, y / 2, 230) * 0.65 + p.noise(x, y, 231) * 0.35;
                let c = if v > 0.68 { [86, 64, 46] } else if v > 0.42 { [70, 52, 38] } else { [52, 38, 28] };
                p.put(x, y, shade(c, (p.noise(x, y, 232) - 0.5) * 12.0));
            }
        }
    }
    // 200 mushroom stem: pale fibrous vertical texture
    {
        let mut p = Painter { buf: &mut buf, tile: t::MUSHROOM_STEM };
        for y in 0..TILE {
            for x in 0..TILE {
                let fiber = (x % 3 == 0) as u8;
                let n = (p.noise(x, y, 233) - 0.5) * 14.0;
                let c = if fiber == 1 { [196, 184, 166] } else { [222, 212, 196] };
                p.put(x, y, shade(c, n));
            }
        }
    }
    // 201 red mushroom cap with white spots; 202 brown cap with darker patches
    for (tile, red) in [(t::MUSHROOM_CAP_RED, true), (t::MUSHROOM_CAP_BROWN, false)] {
        let mut p = Painter { buf: &mut buf, tile };
        for y in 0..TILE {
            for x in 0..TILE {
                let spot = p.noise(x / 3, y / 3, 234) > 0.72 && p.noise(x, y, 235) > 0.45;
                let n = (p.noise(x, y, 236) - 0.5) * 12.0;
                let c = if red {
                    if spot { [238, 230, 224] } else if p.noise(x, y, 237) > 0.55 { [188, 40, 34] } else { [164, 30, 26] }
                } else if spot {
                    [126, 88, 52]
                } else if p.noise(x, y, 238) > 0.55 {
                    [150, 108, 66]
                } else {
                    [130, 92, 56]
                };
                p.put(x, y, shade(c, n));
            }
        }
    }
    // 203 geode shell: smooth dark slate with pale bands
    {
        let mut p = Painter { buf: &mut buf, tile: t::GEODE_SHELL };
        for y in 0..TILE {
            for x in 0..TILE {
                let band = ((x + y * 2) % 9 == 0) || ((x * 2 + y) % 11 == 0);
                let v = p.noise(x / 2, y / 2, 240) * 0.6 + p.noise(x, y, 241) * 0.4;
                let c = if band {
                    [112, 114, 126]
                } else if v > 0.62 {
                    [66, 68, 82]
                } else {
                    [46, 48, 60]
                };
                p.put(x, y, shade(c, (p.noise(x, y, 242) - 0.5) * 10.0));
            }
        }
    }
    // 204 amethyst block: violet crystal facets with bright highlights
    {
        let mut p = Painter { buf: &mut buf, tile: t::AMETHYST_BLOCK };
        for y in 0..TILE {
            for x in 0..TILE {
                let facet = ((x * 3 + y * 5) % 7 + (x + y) % 3) % 5;
                let v = p.noise(x / 2, y / 2, 243);
                let c = match facet {
                    0 => [214, 156, 246],
                    1 => [178, 108, 226],
                    2 => [150, 84, 204],
                    3 => [124, 66, 178],
                    _ => [188, 126, 236],
                };
                let c = if v > 0.78 { [238, 206, 255] } else { c };
                p.put(x, y, shade(c, (p.noise(x, y, 244) - 0.5) * 16.0));
            }
        }
    }
    // 205 prismarine: teal-green stone bricks with sea-weathered veins
    {
        let mut p = Painter { buf: &mut buf, tile: t::PRISMARINE };
        for y in 0..TILE {
            for x in 0..TILE {
                let brick = (y % 5 == 4) || ((x + if (y / 5) % 2 == 0 { 0 } else { 4 }) % 8 == 7);
                let v = p.noise(x / 2, y / 2, 250) * 0.6 + p.noise(x, y, 251) * 0.4;
                let c = if brick {
                    [34, 84, 76]
                } else if v > 0.65 {
                    [96, 168, 150]
                } else if v > 0.38 {
                    [70, 142, 126]
                } else {
                    [50, 118, 106]
                };
                p.put(x, y, shade(c, (p.noise(x, y, 252) - 0.5) * 12.0));
            }
        }
    }
    // 206 sea lantern: pale cyan glowing core with a prismarine frame
    {
        let mut p = Painter { buf: &mut buf, tile: t::SEA_LANTERN };
        for y in 0..TILE {
            for x in 0..TILE {
                let frame = x < 2 || y < 2 || x > 13 || y > 13;
                let d = ((x as f32 - 7.5).powi(2) + (y as f32 - 7.5).powi(2)).sqrt();
                let c = if frame {
                    [70, 132, 120]
                } else if d < 3.0 {
                    [236, 255, 250]
                } else if d < 5.5 {
                    [176, 240, 230]
                } else {
                    [130, 208, 198]
                };
                p.put(x, y, shade(c, (p.noise(x, y, 253) - 0.5) * 10.0));
            }
        }
    }
    // 207..209 preview armor plates: cloth, iron, diamond
    let plates: [[u8; 3]; 3] = [[224, 214, 196], [198, 202, 210], [88, 216, 210]];
    for (i, col) in plates.iter().enumerate() {
        let mut p = Painter { buf: &mut buf, tile: t::ARMOR_CLOTH + i as u8 };
        for y in 0..TILE {
            for x in 0..TILE {
                let v = p.noise(x, y, 254 + i as u32);
                let c = if v > 0.72 { [col[0] / 2 + 120, col[1] / 2 + 120, col[2] / 2 + 120] } else { *col };
                p.put(x, y, shade(c, (v - 0.5) * 12.0));
            }
        }
    }
    // 210..215 wolf, iron golem and horse skins/faces
    {
        let mut p = Painter { buf: &mut buf, tile: t::WOLF_SKIN };
        for y in 0..TILE {
            for x in 0..TILE {
                let c = if p.noise(x, y, 260) > 0.62 { [200, 198, 192] } else { [156, 154, 150] };
                p.put(x, y, shade(c, (p.noise(x, y, 261) - 0.5) * 10.0));
            }
        }
        p.tile = t::WOLF_FACE;
        for y in 0..TILE {
            for x in 0..TILE {
                p.put(x, y, shade([166, 162, 156], (p.noise(x, y, 262) - 0.5) * 8.0));
            }
        }
        for x in [4usize, 5, 10, 11] {
            p.put(x, 5, [30, 28, 28, 255]);
            p.put(x, 6, [30, 28, 28, 255]);
        }
        for x in 6..10 {
            for y in 9..13 {
                p.put(x, y, [62, 58, 56, 255]);
            }
        }
        p.put(7, 10, [20, 18, 18, 255]);
        p.put(8, 10, [20, 18, 18, 255]);
    }
    {
        let mut p = Painter { buf: &mut buf, tile: t::GOLEM_SKIN };
        for y in 0..TILE {
            for x in 0..TILE {
                let c = if p.noise(x / 2, y / 2, 263) > 0.55 { [212, 208, 198] } else { [186, 182, 172] };
                p.put(x, y, shade(c, (p.noise(x, y, 264) - 0.5) * 10.0));
            }
        }
        p.tile = t::GOLEM_FACE;
        for y in 0..TILE {
            for x in 0..TILE {
                p.put(x, y, shade([192, 188, 178], (p.noise(x, y, 265) - 0.5) * 8.0));
            }
        }
        for x in [4usize, 5, 10, 11] {
            p.put(x, 6, [90, 150, 92, 255]);
            p.put(x, 7, [70, 120, 72, 255]);
        }
        for x in [5usize, 6, 9, 10] {
            p.put(x, 11, [110, 62, 52, 255]);
        }
    }
    {
        let mut p = Painter { buf: &mut buf, tile: t::HORSE_SKIN };
        for y in 0..TILE {
            for x in 0..TILE {
                let c = if p.noise(x, y, 266) > 0.65 { [150, 106, 70] } else { [124, 86, 56] };
                p.put(x, y, shade(c, (p.noise(x, y, 267) - 0.5) * 10.0));
            }
        }
        p.tile = t::HORSE_FACE;
        for y in 0..TILE {
            for x in 0..TILE {
                p.put(x, y, shade([136, 94, 62], (p.noise(x, y, 268) - 0.5) * 8.0));
            }
        }
        for x in [4usize, 5] {
            p.put(x, 5, [28, 22, 20, 255]);
        }
        for x in [10usize, 11] {
            p.put(x, 5, [28, 22, 20, 255]);
        }
        for y in 9..13 {
            for x in 6..10 {
                if (x + y) % 2 == 0 {
                    p.put(x, y, [96, 64, 44, 255]);
                }
            }
        }
    }
    // 32 bookshelf
    {
        let mut p = Painter { buf: &mut buf, tile: t::BOOKSHELF };
        let books: [[u8; 3]; 8] = [
            [150, 52, 46], [52, 92, 150], [70, 132, 66], [176, 142, 62],
            [122, 68, 142], [60, 140, 140], [172, 96, 60], [92, 92, 110],
        ];
        for y in 0..TILE {
            for x in 0..TILE {
                let plank = y < 2 || y > 13;
                let n = (p.noise(x, y, 36) - 0.5) * 12.0;
                let c = if plank {
                    if y == 0 || y == 15 { [104, 80, 48] } else { [162, 130, 78] }
                } else if x % 2 == 0 {
                    let idx = ((x / 2) as usize + (y / 7) as usize * 3) % books.len();
                    books[idx]
                } else {
                    [40, 30, 22]
                };
                p.put(x, y, shade(c, n));
            }
        }
    }
    // 33 tall grass
    {
        let mut p = Painter { buf: &mut buf, tile: t::TALL_GRASS };
        p.clear();
        for y in 0..TILE {
            for x in 0..TILE {
                let base_h = 6 + (p.h(x, 0, 38) % 9) as usize;
                let lean = ((TILE - 1 - y) / 5) as usize;
                let bx = x;
                let sx = if bx % 3 == 1 && x < 14 { bx + lean % 2 } else { bx };
                if y >= TILE - base_h && (x == sx) && p.h(x, 0, 39) % 3 != 0 {
                    let d = (p.noise(x, y, 40) - 0.5) * 30.0;
                    p.put(x, y, shade([74, 150, 56], d));
                }
            }
        }
    }
    // 34 poppy
    {
        let mut p = Painter { buf: &mut buf, tile: t::POPPY };
        p.clear();
        for y in 8..TILE { p.put(8, y, [60, 128, 48, 255]); }
        for (x, y) in [(6, 11), (7, 12), (10, 10), (11, 11), (10, 11), (6, 10)] {
            p.put(x, y, [72, 140, 52, 255]);
        }
        for y in 3..8 {
            for x in 6..11 {
                if (x, y) != (8, 5) { p.put(x, y, shade([214, 48, 44], (p.noise(x, y, 41) - 0.5) * 30.0)); }
            }
        }
        p.put(8, 5, [70, 20, 20, 255]);
    }
    // 35 dandelion
    {
        let mut p = Painter { buf: &mut buf, tile: t::DANDELION };
        p.clear();
        for y in 8..TILE { p.put(8, y, [60, 128, 48, 255]); }
        for (x, y) in [(6, 12), (7, 12), (10, 11), (11, 11)] { p.put(x, y, [72, 140, 52, 255]); }
        for y in 4..8 {
            for x in 6..11 {
                let c = if (x == 6 || x == 10) && (y == 4 || y == 7) { continue } else { [246, 218, 54] };
                p.put(x, y, shade(c, (p.noise(x, y, 42) - 0.5) * 24.0));
            }
        }
    }
    // 36 cactus side
    {
        let mut p = Painter { buf: &mut buf, tile: t::CACTUS_SIDE };
        for y in 0..TILE {
            for x in 0..TILE {
                let n = (p.noise(x, y, 43) - 0.5) * 16.0;
                let rib = x % 4 == 0;
                let spine = (x % 4 == 2) && (y % 3 == 0);
                let c = if spine { [30, 52, 26] } else if rib { [48, 100, 42] } else { [76, 140, 58] };
                p.put(x, y, shade(c, n));
            }
        }
    }
    // 37 cactus top
    {
        let mut p = Painter { buf: &mut buf, tile: t::CACTUS_TOP };
        for y in 0..TILE {
            for x in 0..TILE {
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 7.5;
                let r = (dx * dx + dy * dy).sqrt();
                let c = if r > 7.0 { [48, 100, 42] } else if (x + y) % 4 == 0 { [56, 108, 46] } else { [84, 150, 64] };
                p.put(x, y, shade(c, (p.noise(x, y, 44) - 0.5) * 14.0));
            }
        }
    }
    // 38 dead bush
    {
        let mut p = Painter { buf: &mut buf, tile: t::DEAD_BUSH };
        p.clear();
        let c = [118, 86, 50, 255];
        for y in 8..TILE { p.put(8, y, c); p.put(8, y, c); }
        for i in 0..5 {
            p.put(8 - i, 12 - i, c);
            p.put(8 + i, 11 - i, c);
            p.put(7 - i / 2, 7 - i, [104, 76, 44, 255]);
            p.put(9 + i / 2, 6 - i, [104, 76, 44, 255]);
        }
    }
    // 39 obsidian
    {
        let mut p = Painter { buf: &mut buf, tile: t::OBSIDIAN };
        for y in 0..TILE {
            for x in 0..TILE {
                let v = p.noise(x, y, 45);
                let c = if v > 0.78 { [62, 40, 102] } else if v > 0.55 { [36, 26, 58] } else { [22, 16, 34] };
                p.put(x, y, shade(c, (p.noise(x, y, 46) - 0.5) * 14.0));
            }
        }
    }
    // 40..47 wool
    let wool_colors: [[u8; 3]; 8] = [
        [236, 238, 238], [178, 48, 40], [234, 128, 40], [242, 210, 52],
        [86, 152, 46], [58, 86, 182], [142, 62, 172], [34, 34, 40],
    ];
    for (i, col) in wool_colors.iter().enumerate() {
        let mut p = Painter { buf: &mut buf, tile: t::WOOL_WHITE + i as u8 };
        wool(&mut p, *col, 500 + i as u32);
    }
    // 48 solid white
    {
        let mut p = Painter { buf: &mut buf, tile: t::SOLID };
        p.rect(0, 0, TILE, TILE, [255, 255, 255, 255]);
    }
    // mob skins (49..56)
    {
        let mut p = Painter { buf: &mut buf, tile: t::PIG_SKIN };
        p.fill_noise([238, 164, 162], 12.0, 600);
    }
    {
        let mut p = Painter { buf: &mut buf, tile: t::PIG_FACE };
        fence_face(&mut p, [238, 164, 162], [226, 140, 140], 601);
    }
    {
        let mut p = Painter { buf: &mut buf, tile: t::SHEEP_WOOL };
        p.fill_noise([238, 236, 226], 22.0, 602);
    }
    {
        let mut p = Painter { buf: &mut buf, tile: t::SHEEP_FACE };
        fence_face(&mut p, [214, 190, 166], [176, 150, 130], 603);
    }
    {
        let mut p = Painter { buf: &mut buf, tile: t::ZOMBIE_SKIN };
        p.fill_noise([82, 132, 72], 16.0, 604);
    }
    {
        let mut p = Painter { buf: &mut buf, tile: t::ZOMBIE_FACE };
        p.fill_noise([82, 132, 72], 14.0, 605);
        for y in 5..7 {
            for x in 0..TILE {
                if (3..5).contains(&x) || (10..12).contains(&x) {
                    p.put(x, y, [16, 34, 20, 255]);
                }
            }
        }
        for x in 5..11 { p.put(x, 11, [30, 52, 30, 255]); }
    }
    {
        let mut p = Painter { buf: &mut buf, tile: t::COW_SKIN };
        for y in 0..TILE {
            for x in 0..TILE {
                let patch = p.noise(x / 3, y / 3, 606) > 0.55;
                let c = if patch { [52, 40, 34] } else { [232, 228, 220] };
                p.put(x, y, shade(c, (p.noise(x, y, 607) - 0.5) * 12.0));
            }
        }
    }
    {
        let mut p = Painter { buf: &mut buf, tile: t::COW_FACE };
        fence_face(&mut p, [72, 54, 44], [198, 166, 150], 608);
    }

    {
        let mut p = Painter { buf: &mut buf, tile: t::LEG_DARK };
        p.fill_noise([126, 104, 86], 16.0, 700);
    }

    // ---- biome blocks (64..83) ----
    // red sand
    {
        let mut p = Painter { buf: &mut buf, tile: t::RED_SAND };
        p.fill_noise([196, 112, 68], 20.0, 801);
        for y in 0..TILE {
            for x in 0..TILE {
                if p.noise(x, y, 802) > 0.88 { p.put(x, y, [166, 86, 50, 255]); }
            }
        }
    }
    // terracotta colours (banded clay)
    for (tile, base, salt) in [
        (t::TERRA_WHITE, [212, 196, 180u8], 810u32),
        (t::TERRA_ORANGE, [184, 106, 60], 811),
        (t::TERRA_YELLOW, [204, 168, 80], 812),
        (t::TERRA_RED, [150, 74, 58], 813),
        (t::TERRA_BROWN, [112, 74, 54], 814),
    ] {
        let mut p = Painter { buf: &mut buf, tile };
        for y in 0..TILE {
            for x in 0..TILE {
                let strata = if (y + x / 8) % 5 == 0 { -9.0 } else { 0.0 };
                let d = (p.noise(x, y, salt) - 0.5) * 14.0 + strata;
                p.put(x, y, shade(base, d));
            }
        }
    }
    // cherry log side
    {
        let mut p = Painter { buf: &mut buf, tile: t::CHERRY_SIDE };
        for y in 0..TILE {
            for x in 0..TILE {
                let streak = frand(hash2(x as i32, 0, 820));
                let n = (p.noise(x, y, 821) - 0.5) * 12.0;
                let band = if (y + (x % 3) * 2) % 7 == 0 && streak > 0.4 { 22.0 } else { 0.0 };
                let base = 50.0 + streak * 26.0 + band;
                p.put(x, y, shade([(base + 6.0) as u8, (base * 0.68) as u8, (base * 0.80) as u8], n));
            }
        }
    }
    // cherry log top
    {
        let mut p = Painter { buf: &mut buf, tile: t::CHERRY_TOP };
        for y in 0..TILE {
            for x in 0..TILE {
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 7.5;
                let r = (dx * dx + dy * dy).sqrt();
                let c = if r > 7.4 {
                    [58, 40, 48]
                } else if ((r * 1.1) as i32 + (p.h(x, y, 822) % 2) as i32) % 2 == 0 {
                    [200, 146, 154]
                } else {
                    [170, 116, 126]
                };
                p.put(x, y, shade(c, (p.noise(x, y, 823) - 0.5) * 10.0));
            }
        }
    }
    // cherry leaves
    {
        let mut p = Painter { buf: &mut buf, tile: t::CHERRY_LEAVES };
        leaves(&mut p, [252, 204, 226], [240, 160, 196], [218, 126, 170], 824, 14);
    }
    // jungle log side (mossy bark)
    {
        let mut p = Painter { buf: &mut buf, tile: t::JUNGLE_SIDE };
        for y in 0..TILE {
            for x in 0..TILE {
                let streak = frand(hash2(x as i32, 0, 830));
                let n = (p.noise(x, y, 831) - 0.5) * 14.0;
                let moss = p.noise(x / 2, y / 2, 832) > 0.66;
                let c = if moss { [62, 108, 44] } else if streak < 0.3 { [56, 72, 34] } else { [88, 104, 48] };
                p.put(x, y, shade(c, n));
            }
        }
    }
    // jungle log top
    {
        let mut p = Painter { buf: &mut buf, tile: t::JUNGLE_TOP };
        for y in 0..TILE {
            for x in 0..TILE {
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 7.5;
                let r = (dx * dx + dy * dy).sqrt();
                let c = if r > 7.4 {
                    [72, 88, 42]
                } else if ((r * 1.1) as i32 + (p.h(x, y, 833) % 2) as i32) % 2 == 0 {
                    [178, 152, 98]
                } else {
                    [148, 122, 74]
                };
                p.put(x, y, shade(c, (p.noise(x, y, 834) - 0.5) * 10.0));
            }
        }
    }
    // jungle leaves (dense, darker)
    {
        let mut p = Painter { buf: &mut buf, tile: t::JUNGLE_LEAVES };
        leaves(&mut p, [94, 180, 68], [56, 140, 46], [38, 108, 38], 835, 12);
    }
    // acacia (savanna) leaves
    {
        let mut p = Painter { buf: &mut buf, tile: t::ACACIA_LEAVES };
        leaves(&mut p, [164, 178, 88], [134, 152, 66], [106, 124, 52], 837, 18);
    }
    // dry grass plant
    {
        let mut p = Painter { buf: &mut buf, tile: t::DRY_GRASS };
        p.clear();
        for x in 0..TILE {
            if p.h(x, 0, 840) % 4 == 0 {
                continue;
            }
            let bh = 5 + (p.h(x, 0, 841) % 8) as usize;
            let lean = if x % 5 == 2 && x < 14 { 1 } else { 0 };
            for y in (TILE - bh)..TILE {
                let col = if p.noise(x, y, 842) > 0.8 { [188, 168, 84] } else { [150, 134, 64] };
                p.put(x + lean, y, shade(col, (p.noise(x, y, 843) - 0.5) * 18.0));
            }
        }
    }
    // fern plant
    {
        let mut p = Painter { buf: &mut buf, tile: t::FERN };
        p.clear();
        for y in 5..TILE {
            p.put(8, y, [48, 108, 46, 255]);
        }
        for i in 0..5usize {
            let y = 13 - i * 2;
            let c = if i % 2 == 0 { [70u8, 144, 60, 255] } else { [56u8, 124, 52, 255] };
            p.put(8 - 1 - i / 2, y, c);
            p.put(8 + 1 + i / 2, y, c);
            p.put(8 - 2 - i / 2, y - 1, c);
            p.put(8 + 2 + i / 2, y - 1, c);
        }
        p.put(8, 4, [70, 144, 60, 255]);
        p.put(7, 5, [70, 144, 60, 255]);
        p.put(9, 5, [70, 144, 60, 255]);
    }
    // podzol top
    {
        let mut p = Painter { buf: &mut buf, tile: t::PODZOL_TOP };
        for y in 0..TILE {
            for x in 0..TILE {
                let v = p.noise(x, y, 845);
                let c = if v > 0.78 { [152, 106, 54] } else if v < 0.2 { [86, 60, 34] } else { [116, 86, 46] };
                p.put(x, y, shade(c, (p.noise(x, y, 846) - 0.5) * 14.0));
            }
        }
    }
    // podzol side (dirt with podzol cap)
    {
        let mut p = Painter { buf: &mut buf, tile: t::PODZOL_SIDE };
        for x in 0..TILE {
            let depth = 3 + (p.h(x, 0, 847) % 3) as usize;
            for y in 0..TILE {
                let n = (p.noise(x, y, 848) - 0.5) * 22.0;
                if y < depth {
                    let c = if p.noise(x, y, 849) > 0.7 { [148, 104, 54] } else { [114, 84, 46] };
                    p.put(x, y, shade(c, n));
                } else {
                    p.put(x, y, shade([134, 96, 67], n));
                }
            }
        }
    }
    // gold block
    {
        let mut p = Painter { buf: &mut buf, tile: t::GOLD_BLOCK };
        for y in 0..TILE {
            for x in 0..TILE {
                let border = x == 0 || y == 0 || x == 15 || y == 15;
                let frame = x == 1 || y == 1 || x == 14 || y == 14;
                let sheen = if (x + y) % 9 < 2 { 22.0 } else { 0.0 };
                let c = if border {
                    [172, 130, 28]
                } else if frame && (x + y) % 2 == 0 {
                    [232, 186, 48]
                } else {
                    [248, 208, 70]
                };
                p.put(x, y, shade(c, sheen + (p.noise(x, y, 850) - 0.5) * 10.0));
            }
        }
        for (x, y) in [(3, 3), (4, 3), (3, 4), (12, 11), (11, 12)] {
            p.put(x, y, [255, 246, 190, 255]);
        }
    }
    // savanna grass top / side
    {
        let mut p = Painter { buf: &mut buf, tile: t::SAVANNA_TOP };
        for y in 0..TILE {
            for x in 0..TILE {
                let v = p.noise(x, y, 851);
                let c = if v > 0.82 { [178, 168, 86] } else if v < 0.15 { [128, 120, 58] } else { [156, 148, 74] };
                p.put(x, y, shade(c, (p.noise(x, y, 852) - 0.5) * 14.0));
            }
        }
    }
    {
        let mut p = Painter { buf: &mut buf, tile: t::SAVANNA_SIDE };
        for x in 0..TILE {
            let depth = 3 + (p.h(x, 0, 853) % 3) as usize;
            for y in 0..TILE {
                let n = (p.noise(x, y, 854) - 0.5) * 22.0;
                if y < depth {
                    p.put(x, y, shade([156, 148, 74], n));
                } else {
                    p.put(x, y, shade([134, 96, 67], n));
                }
            }
        }
    }

    // ---- item icons (84..118) ----
    // stick
    {
        let mut p = Painter { buf: &mut buf, tile: t::STICK };
        p.clear();
        for i in 0..8 {
            let x = 4 + i;
            let y = 12 - i;
            p.put(x, y, [128, 90, 48, 255]);
            if i < 7 { p.put(x, y - 1, [156, 114, 64, 255]); }
        }
    }
    // generic lump helper for coal / raw ores / foods
    let draw_lump = |buf: &mut [u8], tile: u8, base: [u8; 3], dark: [u8; 3], light: [u8; 3], rx: f32, ry: f32| {
        let mut p = Painter { buf, tile };
        p.clear();
        for y in 0..TILE {
            for x in 0..TILE {
                let dx = (x as f32 + 0.5 - 8.0) / rx;
                let dy = (y as f32 + 0.5 - 8.5) / ry;
                let d = dx * dx + dy * dy;
                let n = frand(hash2(x as i32, y as i32, tile as u32 * 31 + 5));
                if d <= 1.0 - n * 0.18 {
                    let c = if d > 0.72 { dark } else if dx + dy < -0.55 { light } else { base };
                    p.put(x, y, shade(c, (n - 0.5) * 16.0));
                }
            }
        }
    };
    draw_lump(&mut buf, t::COAL, [38, 38, 42], [22, 22, 26], [74, 74, 82], 5.6, 4.8);
    draw_lump(&mut buf, t::RAW_IRON, [198, 150, 118], [150, 104, 78], [228, 190, 156], 5.6, 4.4);
    draw_lump(&mut buf, t::RAW_GOLD, [240, 204, 84], [196, 152, 48], [255, 236, 140], 5.6, 4.4);
    // ingots
    for (tile, base, dark, light) in [
        (t::IRON_INGOT, [208u8, 212, 220], [132u8, 136, 146], [244u8, 246, 250]),
        (t::GOLD_INGOT, [250u8, 212, 70], [184u8, 140, 36], [255u8, 238, 150]),
    ] {
        let mut p = Painter { buf: &mut buf, tile };
        p.clear();
        for y in 5..=11usize {
            let (x0, x1) = if y == 5 { (5, 11) } else if y == 6 { (4, 12) } else if y <= 9 { (3, 13) } else if y == 10 { (3, 13) } else { (4, 12) };
            for x in x0..=x1 {
                let c = if y == 5 || (y == 6 && x > 5) { light } else if y == 11 || x == x1 { dark } else { base };
                p.put(x, y, shade(c, (frand(hash2(x as i32, y as i32, tile as u32)) - 0.5) * 10.0));
            }
        }
    }
    // diamond gem
    {
        let mut p = Painter { buf: &mut buf, tile: t::DIAMOND };
        p.clear();
        for y in 2..14usize {
            for x in 2..14usize {
                let dx = (x as f32 - 7.5).abs();
                let dy = (y as f32 - 7.5).abs();
                if dx + dy <= 6.2 {
                    let c = if dx + dy > 5.0 { [36, 148, 152] } else if (x + y) % 5 < 2 || (x < 7 && y < 7) { [170, 244, 240] } else { [92, 226, 222] };
                    p.put(x, y, shade(c, (frand(hash2(x as i32, y as i32, 812)) - 0.5) * 10.0));
                }
            }
        }
    }
    // tools: 4 tiers x 4 kinds
    let tier_cols: [([u8; 3], [u8; 3], [u8; 3]); 4] = [
        ([166, 132, 80], [110, 84, 48], [200, 168, 112]),   // wood
        ([142, 142, 146], [90, 90, 96], [182, 182, 188]),   // stone
        ([208, 212, 220], [130, 134, 144], [244, 246, 250]), // iron
        ([92, 222, 218], [40, 142, 148], [176, 246, 242]),  // diamond
    ];
    for (tier, (main, dark, light)) in tier_cols.iter().enumerate() {
        for kind in 0..4u8 {
            let tile = t::TOOL_BASE + tier as u8 * 4 + kind;
            let mut p = Painter { buf: &mut buf, tile };
            p.clear();
            let handle = [124u8, 88, 46];
            let handle_d = [82u8, 56, 28];
            let mut plot = |x: i32, y: i32, c: [u8; 3]| {
                if (0..TILE as i32).contains(&x) && (0..TILE as i32).contains(&y) {
                    p.put(x as usize, y as usize, [c[0], c[1], c[2], 255]);
                }
            };
            match kind {
                0 => {
                    // pickaxe: diagonal handle + curved head
                    for i in 0..10 {
                        plot(3 + i, 13 - i, if i % 3 == 0 { handle_d } else { handle });
                    }
                    for x in 4..=12i32 {
                        let dy = (((x - 8) * (x - 8)) as f32 / 13.0).round() as i32;
                        let y = 2 + dy;
                        plot(x, y, *main);
                        plot(x, y + 1, if x < 8 { *light } else { *dark });
                    }
                    plot(4, 5, *dark);
                    plot(12, 5, *dark);
                    plot(13, 4, *light);
                }
                1 => {
                    // axe: diagonal handle + blade on the upper right
                    for i in 0..10 {
                        plot(3 + i, 13 - i, if i % 3 == 0 { handle_d } else { handle });
                    }
                    for y in 1..=8i32 {
                        for x in 5..=12i32 {
                            let dx = (x as f32 - 8.0) / 3.6;
                            let dy = (y as f32 - 4.5) / 3.8;
                            if dx * dx + dy * dy <= 1.0 {
                                let c = if x >= 11 { *light } else if x <= 6 && y >= 6 { *dark } else { *main };
                                plot(x, y, c);
                            }
                        }
                    }
                }
                2 => {
                    // shovel: handle + rounded blade at the top right
                    for i in 0..10 {
                        plot(3 + i, 13 - i, if i % 3 == 0 { handle_d } else { handle });
                    }
                    for y in 1..=7i32 {
                        for x in 7..=14i32 {
                            let dx = (x as f32 - 10.5) / 3.2;
                            let dy = (y as f32 - 4.0) / 3.4;
                            if dx * dx + dy * dy <= 1.0 {
                                let c = if dx + dy < -0.5 { *light } else if dx + dy > 0.6 { *dark } else { *main };
                                plot(x, y, c);
                            }
                        }
                    }
                }
                _ => {
                    // sword: two-pixel blade, crossguard, short handle
                    for i in 0..6i32 {
                        plot(8 + i, 8 - i, *light);
                        plot(9 + i, 8 - i, *main);
                    }
                    plot(13, 2, *light);
                    plot(14, 2, *main);
                    plot(13, 3, *main);
                    plot(3, 8, *dark);
                    plot(4, 9, *dark);
                    plot(6, 11, *dark);
                    plot(7, 12, *dark);
                    for i in 0..4i32 {
                        plot(6 - i, 10 + i, if i == 0 { handle_d } else { handle });
                    }
                    plot(2, 14, handle_d);
                }
            }
        }
    }
    // foods
    let foods: [(u8, [u8; 3], [u8; 3], [u8; 3]); 7] = [
        (t::FOOD_BASE, [238, 152, 152], [190, 104, 108], [252, 196, 196]),
        (t::FOOD_BASE + 1, [172, 112, 66], [118, 72, 40], [208, 150, 96]),
        (t::FOOD_BASE + 2, [198, 76, 72], [140, 44, 46], [232, 118, 110]),
        (t::FOOD_BASE + 3, [126, 74, 46], [84, 46, 28], [164, 104, 66]),
        (t::FOOD_BASE + 4, [214, 126, 126], [160, 82, 86], [240, 172, 168]),
        (t::FOOD_BASE + 5, [142, 94, 54], [94, 58, 34], [178, 126, 80]),
        (t::FOOD_BASE + 6, [118, 124, 58], [78, 86, 40], [154, 156, 82]),
    ];
    for (tile, base, dark, light) in foods {
        draw_lump(&mut buf, tile, base, dark, light, 6.0, 4.2);
    }
    // 216 copper ore: stone with warm orange/teal copper flecks
    {
        let mut p = Painter { buf: &mut buf, tile: t::COPPER_ORE };
        for y in 0..TILE {
            for x in 0..TILE {
                let v = p.noise(x / 2, y / 2, 610) * 0.6 + p.noise(x, y, 611) * 0.4;
                let base = [122 + (v * 18.0) as u8, 122 + (v * 18.0) as u8, 126 + (v * 16.0) as u8];
                let fleck = p.noise(x, y, 612) > 0.72 && p.noise(x / 2, y / 2, 613) > 0.42;
                let c = if fleck {
                    if p.noise(x, y, 614) > 0.6 { [238, 154, 92] } else { [198, 108, 62] }
                } else {
                    base
                };
                p.put(x, y, shade(c, (p.noise(x, y, 615) - 0.5) * 10.0));
            }
        }
    }
    draw_lump(&mut buf, t::RAW_COPPER, [218, 130, 76], [156, 82, 46], [246, 182, 122], 5.4, 4.2);
    // copper ingot
    {
        let mut p = Painter { buf: &mut buf, tile: t::COPPER_INGOT };
        p.clear();
        let (base, dark, light) = ([214u8, 122, 64], [146u8, 78, 42], [250u8, 180, 118]);
        for y in 5..=11usize {
            let (x0, x1) = if y == 5 { (5, 11) } else if y == 6 { (4, 12) } else if y <= 9 { (3, 13) } else if y == 10 { (3, 13) } else { (4, 12) };
            for x in x0..=x1 {
                let c = if y == 5 || (y == 6 && x > 5) { light } else if y == 11 || x == x1 { dark } else { base };
                p.put(x, y, shade(c, (frand(hash2(x as i32, y as i32, 219)) - 0.5) * 10.0));
            }
        }
    }
    // copper/obsidian tool tiles
    {
        let draw_tool = |buf: &mut Vec<u8>, tile: u8, main: [u8; 3], dark: [u8; 3], light: [u8; 3], kind: u8| {
            let mut p = Painter { buf, tile };
            p.clear();
            let handle = [124u8, 88, 46];
            let handle_d = [82u8, 56, 28];
            let mut plot = |x: i32, y: i32, c: [u8; 3]| {
                if (0..TILE as i32).contains(&x) && (0..TILE as i32).contains(&y) {
                    p.put(x as usize, y as usize, [c[0], c[1], c[2], 255]);
                }
            };
            match kind {
                0 => {
                    for i in 0..10 { plot(3 + i, 13 - i, if i % 3 == 0 { handle_d } else { handle }); }
                    for x in 4..=12i32 {
                        let dy = (((x - 8) * (x - 8)) as f32 / 13.0).round() as i32;
                        let y = 2 + dy;
                        plot(x, y, main);
                        plot(x, y + 1, if x < 8 { light } else { dark });
                    }
                    plot(4, 5, dark); plot(12, 5, dark); plot(13, 4, light);
                }
                1 => {
                    for i in 0..10 { plot(3 + i, 13 - i, if i % 3 == 0 { handle_d } else { handle }); }
                    for y in 1..=8i32 {
                        for x in 5..=12i32 {
                            let dx = (x as f32 - 8.0) / 3.6;
                            let dy = (y as f32 - 4.5) / 3.8;
                            if dx * dx + dy * dy <= 1.0 {
                                let c = if x >= 11 { light } else if x <= 6 && y >= 6 { dark } else { main };
                                plot(x, y, c);
                            }
                        }
                    }
                }
                2 => {
                    for i in 0..10 { plot(3 + i, 13 - i, if i % 3 == 0 { handle_d } else { handle }); }
                    for y in 1..=7i32 {
                        for x in 7..=14i32 {
                            let dx = (x as f32 - 10.5) / 3.2;
                            let dy = (y as f32 - 4.0) / 3.4;
                            if dx * dx + dy * dy <= 1.0 {
                                let c = if dx + dy < -0.5 { light } else if dx + dy > 0.6 { dark } else { main };
                                plot(x, y, c);
                            }
                        }
                    }
                }
                _ => {
                    for i in 0..6i32 { plot(8 + i, 8 - i, light); plot(9 + i, 8 - i, main); }
                    plot(13, 2, light); plot(14, 2, main); plot(13, 3, main);
                    plot(3, 8, dark); plot(4, 9, dark); plot(6, 11, dark); plot(7, 12, dark);
                    for i in 0..4i32 { plot(6 - i, 10 + i, if i == 0 { handle_d } else { handle }); }
                    plot(2, 14, handle_d);
                }
            }
        };
        let copper = ([214u8, 122, 64], [146u8, 78, 42], [250u8, 180, 118]);
        let obsidian = ([74u8, 54, 96], [34u8, 24, 52], [138u8, 108, 176]);
        for k in 0..4u8 {
            draw_tool(&mut buf, t::COPPER_TOOL_BASE + k, copper.0, copper.1, copper.2, k);
            draw_tool(&mut buf, t::OBSIDIAN_TOOL_BASE + k, obsidian.0, obsidian.1, obsidian.2, k);
        }
    }
    // 227 spear: long shaft with a copper/iron leaf head
    {
        let mut p = Painter { buf: &mut buf, tile: t::SPEAR };
        p.clear();
        for i in 0..12 {
            p.put(3 + i, 13 - i, if i % 3 == 0 { [92, 64, 36, 255] } else { [136, 96, 52, 255] });
        }
        for (x, y) in [(13usize, 3usize), (14, 2), (12, 3), (13, 2), (14, 3), (11, 4), (13, 4)] {
            p.put(x, y, if (x + y) % 2 == 0 { [214, 218, 226, 255] } else { [156, 162, 174, 255] });
        }
    }
    // 228 hammer: handle + heavy iron head
    {
        let mut p = Painter { buf: &mut buf, tile: t::HAMMER };
        p.clear();
        for i in 0..10 {
            p.put(4 + i, 12 - i, if i % 3 == 0 { [82, 56, 28, 255] } else { [126, 88, 46, 255] });
        }
        for y in 2..=6usize {
            for x in 8..=14usize {
                if !(x == 14 && (y == 2 || y == 6)) {
                    let c = if y == 2 || x == 8 { [204, 208, 218, 255] } else if y == 6 { [104, 108, 120, 255] } else { [156, 160, 172, 255] };
                    p.put(x, y, c);
                }
            }
        }
    }
    // 229 shield: plank face with iron rim
    {
        let mut p = Painter { buf: &mut buf, tile: t::SHIELD };
        p.clear();
        for y in 2..=14usize {
            let half = if y < 10 { 5 } else { 5 - (y - 9) / 2 };
            for x in (8 - half)..=(7 + half) {
                let edge = x == 8 - half || x == 7 + half || y == 2 || (y >= 12 && x != 8 && x != 7);
                let c = if edge { [150, 154, 166, 255] } else if y % 3 == 0 { [142, 100, 56, 255] } else { [104, 72, 40, 255] };
                p.put(x, y, c);
            }
        }
        p.put(7, 5, [196, 200, 210, 255]); p.put(8, 5, [196, 200, 210, 255]);
    }
    // 230 compass: dark dial with a red needle
    {
        let mut p = Painter { buf: &mut buf, tile: t::COMPASS };
        p.clear();
        for y in 2..=13usize {
            for x in 2..=13usize {
                let d = ((x as f32 - 7.5).powi(2) + (y as f32 - 7.5).powi(2)).sqrt();
                if d <= 5.2 {
                    let c = if d > 4.2 { [176, 180, 190, 255] } else { [42, 44, 54, 255] };
                    p.put(x, y, c);
                }
            }
        }
        for i in 0..4 { p.put(7 + i / 2, 7 - i, [220, 64, 56, 255]); p.put(6 - i / 2, 8 + i, [232, 232, 236, 255]); }
    }
    // 231 clock: gold rim, dark face, hands
    {
        let mut p = Painter { buf: &mut buf, tile: t::CLOCK };
        p.clear();
        for y in 2..=13usize {
            for x in 2..=13usize {
                let d = ((x as f32 - 7.5).powi(2) + (y as f32 - 7.5).powi(2)).sqrt();
                if d <= 5.4 {
                    let c = if d > 4.3 { [226, 184, 74, 255] } else { [56, 60, 72, 255] };
                    p.put(x, y, c);
                }
            }
        }
        for y in 4..=7 { p.put(8, y, [238, 220, 160, 255]); }
        for x in 8..=11 { p.put(x, 7, [238, 220, 160, 255]); }
    }
    // 232 lantern: iron frame with a glowing core
    {
        let mut p = Painter { buf: &mut buf, tile: t::LANTERN };
        p.clear();
        for y in 4..=12usize {
            for x in 5..=10usize {
                let frame = x == 5 || x == 10 || y == 4 || y == 12;
                let c = if frame { [84, 86, 96, 255] } else if (x == 7 || x == 8) && (y == 7 || y == 8 || y == 9) { [255, 232, 150, 255] } else { [246, 190, 80, 255] };
                p.put(x, y, c);
            }
        }
        for x in 6..=9 { p.put(x, 3, [96, 98, 108, 255]); }
        p.put(7, 2, [120, 122, 132, 255]); p.put(8, 2, [120, 122, 132, 255]);
    }
    // 233 rope ladder: two ropes with rungs on transparent background (cross sprite)
    {
        let mut p = Painter { buf: &mut buf, tile: t::ROPE_LADDER };
        p.clear();
        for y in 0..TILE {
            p.put(4, y, [180, 148, 96, 255]); p.put(5, y, [140, 110, 68, 255]);
            p.put(10, y, [180, 148, 96, 255]); p.put(11, y, [140, 110, 68, 255]);
        }
        for y in [3usize, 8, 13] {
            for x in 4..=11 { p.put(x, y, [156, 122, 74, 255]); }
        }
    }
    // 234 backpack icon
    {
        let mut p = Painter { buf: &mut buf, tile: t::BACKPACK };
        p.clear();
        for y in 4..=13usize {
            for x in 4..=11usize {
                let c = if y <= 5 && (x == 5 || x == 10) { [120, 84, 46, 255] } else if y == 4 || (x == 6 || x == 9) && y == 9 { [92, 64, 34, 255] } else { [150, 106, 60, 255] };
                p.put(x, y, c);
            }
        }
        for y in 4..=8 { p.put(7, y, [116, 80, 42, 255]); p.put(8, y, [116, 80, 42, 255]); }
    }
    // 235 oak stairs: planks with a stepped shadow
    for (tile, kind) in [(t::OAK_STAIRS, 0u8), (t::OAK_SLAB, 1), (t::OAK_TRAPDOOR, 2)] {
        let mut p = Painter { buf: &mut buf, tile };
        p.clear();
        for y in 0..TILE {
            for x in 0..TILE {
                let line = y % 4 == 0 || (x + (y / 4) * 3) % 8 == 0;
                let plank = if line { [118, 86, 48] } else { [170, 132, 78] };
                let c = match kind {
                    0 => if y < 5 { [196, 156, 94] } else if x + y < 10 { [118, 86, 48] } else { plank },
                    1 => if y >= 8 { [118, 86, 48] } else if y == 0 { [196, 156, 94] } else { plank },
                    _ => if x < 2 || y < 2 || x > 13 || y > 13 || x == 7 || y == 7 { [118, 86, 48] } else { plank },
                };
                p.put(x, y, [c[0], c[1], c[2], 255]);
            }
        }
    }
    // 237 fence: posts and rails
    {
        let mut p = Painter { buf: &mut buf, tile: t::OAK_FENCE };
        p.clear();
        for y in 0..TILE {
            for x in 0..TILE {
                let post = (2..=5).contains(&x) || (10..=13).contains(&x);
                let rail = (3..=4).contains(&y) || (11..=12).contains(&y);
                if post || rail {
                    let c = if post && x % 3 == 0 { [118, 86, 48, 255] } else { [170, 132, 78, 255] };
                    p.put(x, y, c);
                }
            }
        }
    }
    // 239 glass pane: transparent centre with pale frame
    {
        let mut p = Painter { buf: &mut buf, tile: t::GLASS_PANE };
        p.clear();
        for y in 0..TILE {
            for x in 0..TILE {
                if x < 2 || y < 2 || x > 13 || y > 13 {
                    p.put(x, y, [214, 236, 244, 220]);
                } else if (x + y) % 9 == 0 {
                    p.put(x, y, [222, 242, 250, 90]);
                }
            }
        }
    }
    // 240 barrel: vertical staves with iron hoops
    {
        let mut p = Painter { buf: &mut buf, tile: t::BARREL };
        for y in 0..TILE {
            for x in 0..TILE {
                let hoop = y == 2 || y == 3 || y == 12 || y == 13;
                let stave = x % 4 == 0;
                let c = if hoop { [92, 94, 102] } else if stave { [102, 72, 42] } else { [148, 108, 64] };
                p.put(x, y, [c[0], c[1], c[2], 255]);
            }
        }
    }
    // 241 table: tabletop with legs
    {
        let mut p = Painter { buf: &mut buf, tile: t::TABLE };
        p.clear();
        for y in 0..TILE {
            for x in 0..TILE {
                let top = y < 5;
                let leg = (y >= 5) && ((2..=4).contains(&x) || (11..=13).contains(&x));
                if top {
                    let c = if y == 0 { [198, 158, 96, 255] } else if y == 4 { [118, 86, 48, 255] } else { [170, 132, 78, 255] };
                    p.put(x, y, c);
                } else if leg {
                    p.put(x, y, [132, 98, 54, 255]);
                } else {
                    p.put(x, y, [0, 0, 0, 0]);
                }
            }
        }
    }
    // 242 kelp: tall green ribbons on transparent background
    {
        let mut p = Painter { buf: &mut buf, tile: t::KELP };
        p.clear();
        for y in 0..TILE {
            let wob = ((y as f32 * 0.5).sin() * 1.6) as i32;
            for w in 0..3 {
                p.put((6 + w as i32 + wob).clamp(0, 15) as usize, y, if w == 1 { [86, 152, 66, 255] } else { [52, 112, 48, 255] });
            }
        }
    }
    // 243 seagrass: low tufts
    {
        let mut p = Painter { buf: &mut buf, tile: t::SEAGRASS };
        p.clear();
        for x in [3usize, 6, 9, 12] {
            let h = 5 + (x % 3) * 2;
            for y in (TILE - h)..TILE {
                p.put(x + ((y % 3 == 0) as usize), y, [64, 138, 72, 255]);
            }
        }
    }
    // 244 bluebell and 245 white daisy
    for (tile, col, center) in [(t::BLUE_FLOWER, [86u8, 124, 226], [236u8, 232, 140]), (t::WHITE_FLOWER, [236u8, 236, 228], [244u8, 204, 66])] {
        let mut p = Painter { buf: &mut buf, tile };
        p.clear();
        for y in 8..TILE { p.put(8, y, [60, 130, 54, 255]); }
        for (dx, dy) in [(-2i32, -2i32), (2, -2), (-2, 2), (2, 2), (0, -3), (0, 3), (-3, 0), (3, 0)] {
            for oy in 0..2 { for ox in 0..2 {
                let x = (8 + dx + ox).clamp(0, 15) as usize; let y = (6 + dy + oy).clamp(0, 15) as usize;
                p.put(x, y, [col[0], col[1], col[2], 255]);
            }}
        }
        p.put(8, 6, [center[0], center[1], center[2], 255]);
    }
    // 246 autumn leaves: orange/red/gold dappled canopy
    {
        let mut p = Painter { buf: &mut buf, tile: t::AUTUMN_LEAVES };
        for y in 0..TILE { for x in 0..TILE {
            let v = p.noise(x / 2, y / 2, 930) * 0.6 + p.noise(x, y, 931) * 0.4;
            let c = if v > 0.66 { [232, 150, 44] } else if v > 0.42 { [198, 96, 38] } else { [156, 62, 34] };
            p.put(x, y, shade(c, (p.noise(x, y, 932) - 0.5) * 16.0));
        }}
    }
    // 247 autumn log side and 248 top
    {
        let mut p = Painter { buf: &mut buf, tile: t::AUTUMN_LOG_SIDE };
        for y in 0..TILE { for x in 0..TILE {
            let grain = x % 4 == 0 || p.noise(x * 2, y / 3, 933) > 0.68;
            let c = if grain { [76, 50, 34] } else if (x + y) % 7 == 0 { [132, 92, 54] } else { [104, 70, 42] };
            p.put(x, y, [c[0], c[1], c[2], 255]);
        }}
        p.tile = t::AUTUMN_LOG_TOP;
        for y in 0..TILE { for x in 0..TILE {
            let d = ((x as f32 - 7.5).powi(2) + (y as f32 - 7.5).powi(2)).sqrt();
            let ring = ((d * 1.2).sin() * 0.5 + 0.5) > 0.5;
            let c = if d > 6.5 { [92, 62, 38] } else if ring { [148, 104, 62] } else { [116, 78, 46] };
            p.put(x, y, [c[0], c[1], c[2], 255]);
        }}
    }
    // 249 mycelium top and 250 side
    {
        let mut p = Painter { buf: &mut buf, tile: t::MYCELIUM_TOP };
        for y in 0..TILE { for x in 0..TILE {
            let v = p.noise(x, y, 934);
            let c = if v > 0.72 { [196, 188, 190] } else if v > 0.45 { [142, 134, 140] } else { [104, 96, 104] };
            p.put(x, y, shade(c, (p.noise(x, y, 935) - 0.5) * 12.0));
        }}
        p.tile = t::MYCELIUM_SIDE;
        for y in 0..TILE { for x in 0..TILE {
            let n = (p.noise(x, y, 936) - 0.5) * 20.0;
            let depth = 3 + (p.h(x, 0, 937) % 3) as usize;
            if y < depth { p.put(x, y, shade([132, 124, 132], n)); }
            else { p.put(x, y, shade([134, 96, 67], n)); }
        }}
    }
    // 251 end stone: pale porous yellow rock
    {
        let mut p = Painter { buf: &mut buf, tile: t::END_STONE };
        for y in 0..TILE { for x in 0..TILE {
            let v = p.noise(x / 2, y / 2, 940) * 0.6 + p.noise(x, y, 941) * 0.4;
            let c = if v > 0.72 { [236, 232, 184] } else if v > 0.42 { [216, 210, 152] } else { [176, 170, 116] };
            p.put(x, y, shade(c, (p.noise(x, y, 942) - 0.5) * 12.0));
        }}
    }
    // 252 end portal: deep void starfield
    {
        let mut p = Painter { buf: &mut buf, tile: t::END_PORTAL };
        p.clear();
        for y in 0..TILE { for x in 0..TILE {
            let n = p.noise(x, y, 943) * 0.7 + p.noise(x / 2, y / 2, 944) * 0.3;
            let c = if n > 0.80 { [190, 240, 220, 240] } else if n > 0.55 { [70, 40, 120, 220] } else { [8, 6, 18, 210] };
            p.put(x, y, c);
        }}
    }
    // 119 rails: sleepers and two metal rails on dark ballast
    {
        let mut p = Painter { buf: &mut buf, tile: t::RAILS };
        p.clear();
        for y in 0..TILE { for x in 0..TILE {
            let sleeper = y % 4 == 1 || y % 4 == 2;
            let rail = x == 4 || x == 5 || x == 10 || x == 11;
            let c = if rail {
                if x == 4 || x == 10 { [206, 210, 218, 255] } else { [148, 152, 162, 255] }
            } else if sleeper { [128, 90, 52, 255] } else { [96, 96, 100, 200] };
            p.put(x, y, c);
        }}
    }
    // ---- material blocks (tiles 58..63 and 91..95) ----
    {
        // 58 copper block: warm orange metal with a beveled edge, diagonal sheen and rivets
        let mut p = Painter { buf: &mut buf, tile: t::COPPER_BLOCK };
        for y in 0..TILE { for x in 0..TILE {
            let near = x.min(TILE - 1 - x).min(y.min(TILE - 1 - y));
            let mut d = (p.noise(x, y, 1100) - 0.5) * 12.0;
            if near == 0 { d -= 34.0; }
            if near == 1 { d += 13.0; }
            let streak = (x + y * 2) % 16;
            if streak == 2 || streak == 3 { d += 16.0; }
            if near == 0 && (x == 0 || y == 0) { d += 10.0; }
            p.put(x, y, shade([198, 108, 58], d));
        }}
        for &(rx, ry) in &[(2usize, 2usize), (13, 2), (2, 13), (13, 13)] {
            p.put(rx, ry, [255, 196, 140, 255]);
            p.put(rx, ry + 1, [112, 54, 28, 255]);
        }
    }
    {
        // 59 oxidized copper: mottled patina teal with a few exposed copper flecks
        let mut p = Painter { buf: &mut buf, tile: t::OXIDIZED_COPPER };
        for y in 0..TILE { for x in 0..TILE {
            let coarse = p.noise(x / 2, y / 2, 1110);
            let fine = p.noise(x, y, 1111);
            let c = if coarse > 0.68 {
                [52, 100, 86]
            } else if coarse < 0.30 {
                [104, 176, 140]
            } else {
                [70, 144, 118]
            };
            let mut d = (fine - 0.5) * 18.0;
            if fine > 0.94 { d = 0.0; p.put(x, y, [186, 110, 66, 255]); } else { p.put(x, y, shade(c, d)); }
        }}
    }
    {
        // 60 bronze block: aged gold-brown metal, beveled with a soft diagonal glint
        let mut p = Painter { buf: &mut buf, tile: t::BRONZE_BLOCK };
        for y in 0..TILE { for x in 0..TILE {
            let near = x.min(TILE - 1 - x).min(y.min(TILE - 1 - y));
            let mut d = (p.noise(x, y, 1120) - 0.5) * 14.0;
            if near == 0 { d -= 30.0; }
            if near == 1 { d += 12.0; }
            let streak = (x * 2 + y) % 16;
            if streak == 4 || streak == 5 { d += 14.0; }
            let glint = (x + y) == 10 || (x + y) == 11;
            if glint { d += 22.0; }
            p.put(x, y, shade([166, 112, 58], d));
        }}
    }
    {
        // 61 steel block: cool brushed metal with horizontal grain and a bright corner glint
        let mut p = Painter { buf: &mut buf, tile: t::STEEL_BLOCK };
        for y in 0..TILE { for x in 0..TILE {
            let near = x.min(TILE - 1 - x).min(y.min(TILE - 1 - y));
            let mut d = (p.noise(x / 4, y, 1130) - 0.5) * 10.0 + (p.noise(x, y, 1131) - 0.5) * 6.0;
            if y % 3 == 0 { d += 7.0; }
            if near == 0 { d -= 30.0; }
            if near == 1 { d += 11.0; }
            if (x + y) == 9 || (x + y) == 10 { d += 34.0; }
            p.put(x, y, shade([156, 166, 180], d));
        }}
    }
    {
        // 62 marble: creamy stone with wandering grey veins
        let mut p = Painter { buf: &mut buf, tile: t::MARBLE };
        for y in 0..TILE { for x in 0..TILE {
            let wob = (p.noise(x / 3, y / 3, 1140) * 5.0) as i32;
            let vein = ((x as i32 * 2 + y as i32 * 3 + wob) % 19) == 0
                || ((x as i32 * 3 - y as i32 * 2 + wob) % 23) == 0;
            let fine = (p.noise(x, y, 1141) - 0.5) * 10.0;
            if vein {
                p.put(x, y, shade([176, 176, 184], fine * 0.5));
            } else {
                p.put(x, y, shade([226, 222, 212], fine));
            }
        }}
    }
    {
        // 63 polished marble: smooth bright slab with an inset bevel and thin veins
        let mut p = Painter { buf: &mut buf, tile: t::POLISHED_MARBLE };
        for y in 0..TILE { for x in 0..TILE {
            let near = x.min(TILE - 1 - x).min(y.min(TILE - 1 - y));
            let wob = (p.noise(x / 4, y / 4, 1150) * 4.0) as i32;
            let vein = ((x as i32 * 2 + y as i32 + wob) % 27) == 0;
            let mut d = (p.noise(x, y, 1151) - 0.5) * 6.0;
            if near == 0 {
                d += if x == 0 || y == 0 { 10.0 } else { -26.0 };
            } else if near == 1 {
                d += 10.0;
            }
            if (x + y) == 8 || (x + y) == 9 { d += 12.0; }
            let base = if vein { [206, 204, 198] } else { [238, 236, 230] };
            p.put(x, y, shade(base, d));
        }}
    }
    {
        // 91 slate: dark blue-grey layered stone with horizontal strata
        let mut p = Painter { buf: &mut buf, tile: t::SLATE };
        for y in 0..TILE { for x in 0..TILE {
            let band = p.noise(0, y / 2, 1160) - 0.5;
            let fine = p.noise(x, y, 1161) - 0.5;
            let mut d = band * 24.0 + fine * 10.0;
            if y % 5 == 2 { d -= 8.0; }
            p.put(x, y, shade([76, 84, 98], d));
        }}
    }
    {
        // 92 polished slate: deep smooth slab with a light bevel edge and faint sheen streak
        let mut p = Painter { buf: &mut buf, tile: t::POLISHED_SLATE };
        for y in 0..TILE { for x in 0..TILE {
            let near = x.min(TILE - 1 - x).min(y.min(TILE - 1 - y));
            let mut d = (p.noise(x, y, 1170) - 0.5) * 8.0;
            if near == 0 {
                d += if x == 0 || y == 0 { 18.0 } else { -18.0 };
            } else if near == 1 {
                d += 12.0;
            }
            let streak = (x + y * 2) % 16;
            if streak == 3 || streak == 4 { d += 10.0; }
            p.put(x, y, shade([58, 66, 82], d));
        }}
    }
    {
        // 93 crystal block: faceted pale cyan gem with bright diagonal facets
        let mut p = Painter { buf: &mut buf, tile: t::CRYSTAL_BLOCK };
        for y in 0..TILE { for x in 0..TILE {
            let c = if x + y < 9 {
                [178, 238, 248]
            } else if x + y > 22 {
                [104, 178, 202]
            } else if x > y {
                [152, 224, 240]
            } else {
                [126, 202, 224]
            };
            let mut d = (p.noise(x, y, 1180) - 0.5) * 8.0;
            if (x + y) % 7 == 0 { d += 14.0; }
            if (x as i32 - y as i32).abs() == 0 { d += 10.0; }
            p.put(x, y, shade(c, d));
        }}
        p.put(4, 3, [236, 252, 255, 255]);
        p.put(5, 3, [226, 248, 255, 255]);
        p.put(4, 4, [210, 244, 252, 255]);
    }
    {
        // 94 glow crystal: self-lit radial cyan core with a bright cross sparkle
        let mut p = Painter { buf: &mut buf, tile: t::GLOW_CRYSTAL };
        for y in 0..TILE { for x in 0..TILE {
            let dx = x as f32 - 7.5;
            let dy = y as f32 - 7.5;
            let k = ((dx * dx + dy * dy).sqrt() / 10.6).clamp(0.0, 1.0);
            let r = 244.0 + (112.0 - 244.0) * k;
            let g = 254.0 + (218.0 - 254.0) * k;
            let b = 255.0 + (236.0 - 255.0) * k;
            let mut c = [r as u8, g as u8, b as u8, 255];
            if x == 7 || x == 8 || y == 7 || y == 8 {
                let t = ((x as f32 - 7.5).abs() + (y as f32 - 7.5).abs()).min(7.0);
                c = [(250.0 - t * 3.0) as u8, 255, 255, 255];
            }
            let n = (p.noise(x, y, 1190) - 0.5) * 8.0;
            p.put(x, y, shade([c[0], c[1], c[2]], n));
        }}
    }
    {
        // 95 dark glass: deep blue-black pane with a pale frame and diagonal reflections
        let mut p = Painter { buf: &mut buf, tile: t::DARK_GLASS };
        for y in 0..TILE { for x in 0..TILE {
            let frame = x == 0 || y == 0 || x == TILE - 1 || y == TILE - 1;
            let inner_edge = x == 1 || y == 1 || x == TILE - 2 || y == TILE - 2;
            let c = if frame {
                [98, 128, 164]
            } else if inner_edge {
                [56, 78, 108]
            } else {
                [36, 54, 82]
            };
            let mut d = (p.noise(x, y, 1200) - 0.5) * 10.0;
            let streak = x + y;
            if !frame && (streak == 10 || streak == 11) { d += 52.0; }
            if !frame && (streak == 14) { d += 22.0; }
            p.put(x, y, shade(c, d));
        }}
    }
    // ---- second-detail polish pass over the core terrain tiles ----
    polish_tiles(&mut buf);
    // ---- player skin (120..125), default Steve colours; repainted live by the character editor ----
    paint_player_tiles(&mut buf, &SkinColors::default());

    buf
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SkinColors {
    pub skin: [u8; 3],
    pub hair: [u8; 3],
    pub shirt: [u8; 3],
    pub pants: [u8; 3],
    pub shoes: [u8; 3],
}

impl Default for SkinColors {
    fn default() -> Self {
        Self { skin: [198, 148, 116], hair: [74, 52, 36], shirt: [0, 168, 168], pants: [62, 62, 168], shoes: [70, 70, 76] }
    }
}

pub const SKIN_ROWS: usize = 5;
pub const SKIN_COLS: usize = 10;

pub fn skin_palette(row: usize) -> &'static [[u8; 3]] {
    match row {
        0 => &[
            [252, 224, 198], [232, 190, 154], [198, 148, 116], [160, 112, 82], [116, 80, 56],
            [82, 56, 40], [126, 166, 104], [178, 216, 232], [206, 142, 180], [150, 150, 156],
        ],
        1 => &[
            [28, 24, 22], [74, 52, 36], [120, 82, 44], [166, 112, 52], [216, 182, 98],
            [168, 64, 42], [152, 152, 158], [232, 232, 232], [64, 96, 196], [232, 124, 192],
        ],
        2 => &[
            [0, 168, 168], [188, 52, 48], [70, 142, 60], [54, 86, 182], [242, 206, 62],
            [236, 132, 42], [132, 62, 172], [42, 42, 48], [236, 236, 236], [236, 132, 184],
        ],
        3 => &[
            [62, 62, 168], [36, 36, 42], [92, 92, 104], [112, 78, 50], [94, 104, 58],
            [124, 46, 54], [34, 46, 104], [40, 124, 124], [192, 162, 122], [228, 228, 232],
        ],
        _ => &[
            [70, 70, 76], [24, 24, 28], [96, 64, 40], [220, 220, 224], [176, 48, 42],
            [52, 84, 168], [70, 140, 62], [232, 188, 52], [232, 130, 190], [130, 60, 160],
        ],
    }
}

/// Paint the six player-skin tiles into an atlas buffer (called at startup and by the editor).
/// Paint registered mod item tiles (235..) with each item's colour.
/// Override atlas tiles with 16x16 RGBA textures imported from Minecraft resource packs.
pub fn apply_mod_textures(buf: &mut [u8]) {
    for (tile, px) in crate::mods::texture_patches() {
        let col = (tile as usize) % 16;
        let row = (tile as usize) / 16;
        for y in 0..16 {
            for x in 0..16 {
                let dst = (((row * 16 + y) * (TILE * COLS)) + col * 16 + x) * 4;
                let src = (y * 16 + x) * 4;
                if dst + 4 <= buf.len() {
                    buf[dst..dst + 4].copy_from_slice(&px[src..src + 4]);
                }
            }
        }
    }
}

pub fn paint_mod_tiles(buf: &mut [u8]) {
    for (tile, col) in crate::mods::painted_tiles() {
        let mut p = Painter { buf, tile };
        p.clear();
        let dark = [col[0].saturating_sub(70), col[1].saturating_sub(70), col[2].saturating_sub(70), 255];
        let light = [col[0].saturating_add(50), col[1].saturating_add(50), col[2].saturating_add(50), 255];
        for y in 0..TILE {
            for x in 0..TILE {
                let far = x == 0 || y == 0 || x == TILE - 1 || y == TILE - 1;
                let near = x == 1 || y == 1 || x == TILE - 2 || y == TILE - 2;
                if far && (x + y) % 2 == 0 {
                    continue;
                }
                let n = (frand(hash2(x as i32, y as i32, 900 + tile as u32)) - 0.5) * 18.0;
                let c = if far {
                    dark
                } else if near {
                    light
                } else if (x + y) % 7 == 0 {
                    [col[0], col[1], col[2], 255]
                } else {
                    [col[0], col[1], col[2], 255]
                };
                p.put(x, y, shade([c[0], c[1], c[2]], n));
            }
        }
    }
}

pub fn paint_player_tiles(buf: &mut [u8], c: &SkinColors) {
    // face: 8x8 logical texels drawn as 2x2 pixel blocks (hair, brows, eyes, nose, mouth)
    {
        let mut p = Painter { buf, tile: t::PLAYER_FACE };
        for y in 0..TILE {
            for x in 0..TILE {
                p.put(x, y, shade(c.skin, (p.noise(x, y, 900) - 0.5) * 8.0));
            }
        }
        let mut put8 = |gx: usize, gy: usize, col: [u8; 3]| {
            for dy in 0..2 {
                for dx in 0..2 {
                    p.put(gx * 2 + dx, gy * 2 + dy, [col[0], col[1], col[2], 255]);
                }
            }
        };
        let hair = c.hair;
        for gx in 0..8 {
            put8(gx, 0, hair);
            put8(gx, 1, hair);
        }
        put8(0, 2, hair);
        put8(1, 2, hair);
        put8(6, 2, hair);
        put8(7, 2, hair);
        // eyebrows
        put8(1, 3, hair);
        put8(2, 3, hair);
        put8(5, 3, hair);
        put8(6, 3, hair);
        // eyes: white outer, coloured iris inner
        let white = [236, 236, 236u8];
        let iris = [70, 86, 176u8];
        put8(1, 4, white);
        put8(2, 4, iris);
        put8(5, 4, iris);
        put8(6, 4, white);
        // nose (slightly darker skin)
        let nose = [c.skin[0].saturating_sub(24), c.skin[1].saturating_sub(24), c.skin[2].saturating_sub(22)];
        put8(3, 5, nose);
        put8(4, 5, nose);
        // mouth
        let mouth = [c.skin[0].saturating_sub(70), c.skin[1].saturating_sub(60), c.skin[2].saturating_sub(52)];
        put8(2, 6, mouth);
        put8(3, 6, mouth);
        put8(4, 6, mouth);
        put8(5, 6, mouth);
        // subtle chin shadow
        let chin = [c.skin[0].saturating_sub(18), c.skin[1].saturating_sub(18), c.skin[2].saturating_sub(16)];
        for gx in 1..7 {
            put8(gx, 7, chin);
        }
    }
    {
        let mut p = Painter { buf, tile: t::PLAYER_HAIR };
        p.fill_noise(c.hair, 18.0, 902);
    }
    {
        let mut p = Painter { buf, tile: t::PLAYER_SKIN };
        p.fill_noise(c.skin, 10.0, 903);
    }
    {
        let mut p = Painter { buf, tile: t::PLAYER_SHIRT };
        p.fill_noise(c.shirt, 12.0, 904);
        // collar and belt bands
        for x in 0..TILE {
            p.put(x, 0, shade([c.shirt[0].saturating_sub(22), c.shirt[1].saturating_sub(22), c.shirt[2].saturating_sub(22)], 0.0));
            for y in 13..TILE {
                p.put(x, y, shade([c.shirt[0].saturating_sub(26), c.shirt[1].saturating_sub(26), c.shirt[2].saturating_sub(26)], (p.noise(x, y, 905) - 0.5) * 10.0));
            }
        }
    }
    {
        let mut p = Painter { buf, tile: t::PLAYER_PANTS };
        p.fill_noise(c.pants, 12.0, 906);
    }
    {
        let mut p = Painter { buf, tile: t::PLAYER_SHOES };
        p.fill_noise(c.shoes, 10.0, 907);
        for x in 0..TILE {
            for y in 12..TILE {
                p.put(x, y, shade([c.shoes[0].saturating_sub(28), c.shoes[1].saturating_sub(28), c.shoes[2].saturating_sub(28)], 0.0));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile_avg(buf: &[u8], tile: u8) -> [f32; 3] {
        let col = tile as usize % COLS;
        let row = tile as usize / COLS;
        let mut acc = [0.0f32; 3];
        let mut n = 0.0;
        for y in 0..TILE {
            for x in 0..TILE {
                let i = ((row * TILE + y) * SIZE + col * TILE + x) * 4;
                acc[0] += buf[i] as f32 / 255.0;
                acc[1] += buf[i + 1] as f32 / 255.0;
                acc[2] += buf[i + 2] as f32 / 255.0;
                n += 1.0;
            }
        }
        [acc[0] / n, acc[1] / n, acc[2] / n]
    }

    #[test]
    fn material_tiles_are_painted_and_distinct() {
        let buf = build_atlas();
        let copper = tile_avg(&buf, t::COPPER_BLOCK);
        assert!(copper[0] > copper[2] + 0.2, "copper should be warm orange: {copper:?}");
        let ox = tile_avg(&buf, t::OXIDIZED_COPPER);
        assert!(ox[1] > ox[0] && ox[1] > ox[2], "oxidized copper should be green-teal: {ox:?}");
        let bronze = tile_avg(&buf, t::BRONZE_BLOCK);
        assert!(bronze[0] > bronze[2], "bronze should be golden brown: {bronze:?}");
        let steel = tile_avg(&buf, t::STEEL_BLOCK);
        assert!(steel[2] > steel[0] && steel[0] > 0.4, "steel should be cool pale grey: {steel:?}");
        let marble = tile_avg(&buf, t::MARBLE);
        assert!(marble[0] > 0.75 && marble[1] > 0.75 && marble[2] > 0.7, "marble should be bright cream: {marble:?}");
        let pm = tile_avg(&buf, t::POLISHED_MARBLE);
        assert!(pm[0] > marble[0], "polished marble should be brighter than marble");
        let slate = tile_avg(&buf, t::SLATE);
        assert!(slate[0] < 0.45 && slate[2] > slate[0], "slate should be dark blue-grey: {slate:?}");
        let ps = tile_avg(&buf, t::POLISHED_SLATE);
        assert!(ps[2] > ps[0] && ps[0] < slate[0], "polished slate should be deep blue: {ps:?}");
        let crystal = tile_avg(&buf, t::CRYSTAL_BLOCK);
        assert!(crystal[1] > 0.65 && crystal[2] > crystal[0], "crystal should be pale cyan: {crystal:?}");
        let glow = tile_avg(&buf, t::GLOW_CRYSTAL);
        assert!(glow[1] > 0.8 && glow[2] > 0.8 && glow[0] > 0.55, "glow crystal should be bright cyan-white: {glow:?}");
        let dg = tile_avg(&buf, t::DARK_GLASS);
        assert!(dg[2] > dg[0] && dg[2] < 0.55, "dark glass should be deep blue: {dg:?}");
        // every material tile must be fully opaque (all 256 pixels painted)
        for tile in [t::COPPER_BLOCK, t::OXIDIZED_COPPER, t::BRONZE_BLOCK, t::STEEL_BLOCK, t::MARBLE,
                     t::POLISHED_MARBLE, t::SLATE, t::POLISHED_SLATE, t::CRYSTAL_BLOCK, t::GLOW_CRYSTAL, t::DARK_GLASS] {
            let col = tile as usize % COLS;
            let row = tile as usize / COLS;
            let mut opaque = 0;
            for y in 0..TILE {
                for x in 0..TILE {
                    let i = ((row * TILE + y) * SIZE + col * TILE + x) * 4;
                    if buf[i + 3] == 255 {
                        opaque += 1;
                    }
                }
            }
            assert_eq!(opaque, 256, "material tile {tile} has transparent pixels");
        }
    }

    #[test]
    fn key_tiles_have_expected_colours() {
        let buf = build_atlas();
        let snow = tile_avg(&buf, t::SNOW);
        assert!(snow[0] > 0.85 && snow[1] > 0.85 && snow[2] > 0.85, "snow tile is not white: {snow:?}");
        let grass = tile_avg(&buf, t::GRASS_TOP);
        assert!(grass[1] > grass[0] && grass[1] > grass[2], "grass top is not green: {grass:?}");
        let water = tile_avg(&buf, t::WATER);
        assert!(water[2] > water[0], "water is not blue: {water:?}");
        let lava = tile_avg(&buf, t::LAVA);
        assert!(lava[0] > lava[1] && lava[1] > lava[2] && lava[0] > 0.6, "lava is not glowing orange: {lava:?}");
        let lamp_off = tile_avg(&buf, t::REDSTONE_LAMP_OFF);
        let lamp_on = tile_avg(&buf, t::REDSTONE_LAMP_ON);
        assert!(lamp_on[0] > lamp_off[0] + 0.2 && lamp_on[0] > lamp_on[2], "lamp on must glow brighter than off: {lamp_on:?} vs {lamp_off:?}");
        let ore = tile_avg(&buf, t::REDSTONE_ORE);
        assert!(ore[0] > ore[1], "redstone ore should have red flecks: {ore:?}");
        let glow = tile_avg(&buf, t::GLOWSTONE);
        assert!(glow[0] > 0.6 && glow[1] > 0.45, "glowstone should be bright warm yellow: {glow:?}");
        let netherrack = tile_avg(&buf, t::NETHERRACK);
        assert!(netherrack[0] > netherrack[1] * 1.5 && netherrack[0] > netherrack[2] * 1.5, "netherrack should be dark red: {netherrack:?}");
        let plate_off = tile_avg(&buf, t::PRESSURE_PLATE_OFF);
        let plate_on = tile_avg(&buf, t::PRESSURE_PLATE_ON);
        assert!(plate_on[0] > plate_off[0], "lit pressure plate should be redder/brighter");
        // every armor tile must contain at least one solid bright pixel
        for k in 0..12u8 {
            let tile = t::ARMOR_BASE + k;
            let col = tile as usize % COLS;
            let row = tile as usize / COLS;
            let mut painted = 0;
            for y in 0..TILE {
                for x in 0..TILE {
                    let i = ((row * TILE + y) * SIZE + col * TILE + x) * 4;
                    if buf[i + 3] > 200 && buf[i] as u32 + buf[i + 1] as u32 + buf[i + 2] as u32 > 200 {
                        painted += 1;
                    }
                }
            }
            assert!(painted > 20, "armor tile {} looks empty ({} pixels)", tile, painted);
        }
        let prismarine = tile_avg(&buf, t::PRISMARINE);
        assert!(prismarine[1] > prismarine[0] && prismarine[2] > prismarine[0], "prismarine should be teal: {prismarine:?}");
        let lantern = tile_avg(&buf, t::SEA_LANTERN);
        assert!(lantern[1] > 0.6 && lantern[2] > 0.6, "sea lantern should be pale cyan: {lantern:?}");
        let amethyst = tile_avg(&buf, t::AMETHYST_BLOCK);
        assert!(amethyst[0] > amethyst[1] && amethyst[2] > amethyst[1], "amethyst should be violet: {amethyst:?}");
        let mud = tile_avg(&buf, t::MUD);
        assert!(mud[0] > mud[2], "mud should be warm brown: {mud:?}");
        let red_cap = tile_avg(&buf, t::MUSHROOM_CAP_RED);
        assert!(red_cap[0] > red_cap[1] * 1.4, "red mushroom cap should be red: {red_cap:?}");
        let tnt = tile_avg(&buf, t::TNT);
        assert!(tnt[0] > tnt[1] * 1.6, "TNT tile should be red: {tnt:?}");
        let obs_on = tile_avg(&buf, t::OBSERVER_ON);
        let obs_off = tile_avg(&buf, t::OBSERVER);
        assert!(obs_on[0] > obs_off[0], "lit observer eye should be brighter red than idle");
        // fire is warm and has transparent pixels (cross sprite)
        let fx = t::FIRE as usize % COLS;
        let fy = t::FIRE as usize / COLS;
        let fi = ((fy * TILE + 0) * SIZE + fx * TILE + 0) * 4;
        assert_eq!(buf[fi + 3], 0, "fire sprite background must be transparent");
        let cherry = tile_avg(&buf, t::CHERRY_LEAVES);
        assert!(cherry[0] > 0.7 && cherry[2] > 0.55, "cherry leaves are not pink: {cherry:?}");
        let terra = tile_avg(&buf, t::TERRA_ORANGE);
        assert!(terra[0] > terra[1] && terra[1] > terra[2], "terracotta orange wrong: {terra:?}");
        // player skin tiles must be painted (opaque)
        for tile in [t::PLAYER_FACE, t::PLAYER_HAIR, t::PLAYER_SKIN, t::PLAYER_SHIRT, t::PLAYER_PANTS] {
            let col = tile as usize % COLS;
            let row = tile as usize / COLS;
            let i = ((row * TILE + 8) * SIZE + col * TILE + 8) * 4;
            assert_eq!(buf[i + 3], 255, "player tile {tile} missing alpha");
            assert!(buf[i] as u32 + buf[i + 1] as u32 + buf[i + 2] as u32 > 60, "player tile {tile} is black");
        }
    }
}
