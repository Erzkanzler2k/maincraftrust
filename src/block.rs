// Block registry: ids, properties and texture tiles.

use crate::atlas::t;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BlockKind {
    Air,
    Cube,
    Plant,
    Liquid,
}

#[derive(Clone, Copy)]
pub struct BlockDef {
    pub name: &'static str,
    pub kind: BlockKind,
    pub top: u8,
    pub bottom: u8,
    pub side: u8,
    pub solid: bool,
    pub opaque: bool,
    pub hardness: f32, // seconds-ish; < 0 = unbreakable
    pub drop: u8,
    pub replaceable: bool,
}

pub const AIR: u8 = 0;
pub const GRASS: u8 = 1;
pub const DIRT: u8 = 2;
pub const STONE: u8 = 3;
pub const COBBLE: u8 = 4;
pub const SAND: u8 = 5;
pub const SANDSTONE: u8 = 6;
pub const GRAVEL: u8 = 7;
pub const OAK_LOG: u8 = 8;
pub const OAK_LEAVES: u8 = 9;
pub const OAK_PLANKS: u8 = 10;
pub const BIRCH_LOG: u8 = 11;
pub const BIRCH_LEAVES: u8 = 12;
pub const WATER: u8 = 13;
pub const GLASS: u8 = 14;
pub const SNOW: u8 = 15;
pub const ICE: u8 = 16;
pub const BEDROCK: u8 = 17;
pub const COAL_ORE: u8 = 18;
pub const IRON_ORE: u8 = 19;
pub const GOLD_ORE: u8 = 20;
pub const DIAMOND_ORE: u8 = 21;
pub const BRICKS: u8 = 22;
pub const STONE_BRICKS: u8 = 23;
pub const CRAFTING_TABLE: u8 = 24;
pub const FURNACE: u8 = 25;
pub const BOOKSHELF: u8 = 26;
pub const TALL_GRASS: u8 = 27;
pub const POPPY: u8 = 28;
pub const DANDELION: u8 = 29;
pub const CACTUS: u8 = 30;
pub const DEAD_BUSH: u8 = 31;
pub const OBSIDIAN: u8 = 32;
pub const WOOL_WHITE: u8 = 33;
pub const WOOL_RED: u8 = 34;
pub const WOOL_ORANGE: u8 = 35;
pub const WOOL_YELLOW: u8 = 36;
pub const WOOL_GREEN: u8 = 37;
pub const WOOL_BLUE: u8 = 38;
pub const WOOL_PURPLE: u8 = 39;
pub const WOOL_BLACK: u8 = 40;
pub const RED_SAND: u8 = 41;
pub const TERRA_WHITE: u8 = 42;
pub const TERRA_ORANGE: u8 = 43;
pub const TERRA_YELLOW: u8 = 44;
pub const TERRA_RED: u8 = 45;
pub const TERRA_BROWN: u8 = 46;
pub const CHERRY_LOG: u8 = 47;
pub const CHERRY_LEAVES: u8 = 48;
pub const JUNGLE_LOG: u8 = 49;
pub const JUNGLE_LEAVES: u8 = 50;
pub const ACACIA_LEAVES: u8 = 51;
pub const DRY_GRASS: u8 = 52;
pub const FERN: u8 = 53;
pub const PODZOL: u8 = 54;
pub const GOLD_BLOCK: u8 = 55;
pub const SAVANNA_GRASS: u8 = 56;
// flowing water: levels 1..7 plus full-height falling water
pub const FLOW1: u8 = 57;
pub const FLOW2: u8 = 58;
pub const FLOW3: u8 = 59;
pub const FLOW4: u8 = 60;
pub const FLOW5: u8 = 61;
pub const FLOW6: u8 = 62;
pub const FLOW7: u8 = 63;
pub const FALLING_WATER: u8 = 64;
// village blocks
pub const CHEST: u8 = 65;
pub const FARMLAND: u8 = 66;
// dungeon / mineshaft blocks
pub const MOSSY_COBBLE: u8 = 67;
pub const SPAWNER: u8 = 68;
// cave decoration (cross-sprite plants)
pub const STALAGMITE: u8 = 69;
pub const STALACTITE: u8 = 70;
pub const GLOW_MUSHROOM: u8 = 71;
pub const CAVE_MUSHROOM: u8 = 72;
pub const CAVE_MOSS: u8 = 73;
/// light source (cross-sprite plant, emits block light 14)
pub const TORCH: u8 = 74;
// lava: source, 4 flow levels and a full-height falling column
pub const LAVA: u8 = 75;
pub const LAVA_FLOW1: u8 = 76;
pub const LAVA_FLOW2: u8 = 77;
pub const LAVA_FLOW3: u8 = 78;
pub const LAVA_FLOW4: u8 = 79;
pub const LAVA_FALLING: u8 = 80;
// redstone: ore, dust wire, torch, lever, lamp (off/on) and door (closed/open)
pub const REDSTONE_ORE: u8 = 81;
pub const REDSTONE_WIRE: u8 = 82;
pub const REDSTONE_TORCH: u8 = 83;
pub const LEVER: u8 = 84;
pub const REDSTONE_LAMP_OFF: u8 = 85;
pub const REDSTONE_LAMP_ON: u8 = 86;
pub const DOOR_CLOSED: u8 = 87;
pub const DOOR_OPEN: u8 = 88;
// nether dimension: terrain blocks, structure bricks, quartz ore and the portal field
pub const NETHERRACK: u8 = 89;
pub const SOUL_SAND: u8 = 90;
pub const GLOWSTONE: u8 = 91;
pub const NETHER_BRICK: u8 = 92;
pub const NETHER_QUARTZ_ORE: u8 = 93;
pub const NETHER_PORTAL: u8 = 94;
// redstone mechanics: pistons + head, pressure plate (off/on) and repeater (off/on)
pub const PISTON: u8 = 95;
pub const STICKY_PISTON: u8 = 96;
pub const PISTON_HEAD: u8 = 97;
pub const PRESSURE_PLATE_OFF: u8 = 98;
pub const PRESSURE_PLATE_ON: u8 = 99;
pub const REPEATER_OFF: u8 = 100;
pub const REPEATER_ON: u8 = 101;
/// burning fire block (ignited with the portal igniter, spreads over flammable blocks)
pub const FIRE: u8 = 102;
// TNT (idle/armed) and observer (idle/pulsing)
pub const TNT: u8 = 103;
pub const TNT_ARMED: u8 = 104;
pub const OBSERVER: u8 = 105;
pub const OBSERVER_ON: u8 = 106;
// new-biome blocks: bamboo, mud and giant mushroom parts
pub const BAMBOO: u8 = 107;
pub const MUD: u8 = 108;
pub const MUSHROOM_STEM: u8 = 109;
pub const MUSHROOM_CAP_RED: u8 = 110;
pub const MUSHROOM_CAP_BROWN: u8 = 111;
// crystal geode blocks in deep caves
pub const GEODE_SHELL: u8 = 112;
pub const AMETHYST_BLOCK: u8 = 113;
// ocean monument blocks
pub const PRISMARINE: u8 = 114;
pub const SEA_LANTERN: u8 = 115;
pub const COPPER_ORE: u8 = 116;
pub const ROPE_LADDER: u8 = 117;
pub const OAK_STAIRS: u8 = 118;
pub const OAK_SLAB: u8 = 119;
pub const OAK_FENCE: u8 = 120;
pub const OAK_TRAPDOOR: u8 = 121;
pub const GLASS_PANE: u8 = 122;
pub const BARREL: u8 = 123;
pub const TABLE: u8 = 124;
// biomes & flora batch
pub const MYCELIUM: u8 = 125;
pub const KELP: u8 = 126;
pub const SEAGRASS: u8 = 127;
pub const BLUE_FLOWER: u8 = 128;
pub const WHITE_FLOWER: u8 = 129;
pub const AUTUMN_LOG: u8 = 130;
pub const AUTUMN_LEAVES: u8 = 131;
pub const BREWING_STAND: u8 = 132;
pub const END_STONE: u8 = 133;
pub const END_PORTAL_FRAME: u8 = 134;
pub const END_PORTAL: u8 = 135;
pub const RAILS: u8 = 136;
pub const ANVIL: u8 = 137;
pub const QUEST_BOARD: u8 = 138;
pub const AETHER_STONE: u8 = 139;
pub const AETHER_GRASS: u8 = 140;
pub const AETHER_ORE: u8 = 141;
pub const AETHER_PORTAL: u8 = 142;
// farm crops: 3 growth stages per crop (0 sprout, 1 growing, 2 ripe)
pub const WHEAT_0: u8 = 143;
pub const WHEAT_1: u8 = 144;
pub const WHEAT_2: u8 = 145;
pub const CARROT_0: u8 = 146;
pub const CARROT_1: u8 = 147;
pub const CARROT_2: u8 = 148;
pub const POTATO_0: u8 = 149;
pub const POTATO_1: u8 = 150;
pub const POTATO_2: u8 = 151;
pub const TOMATO_0: u8 = 152;
pub const TOMATO_1: u8 = 153;
pub const TOMATO_2: u8 = 154;
pub const STRAWBERRY_0: u8 = 155;
pub const STRAWBERRY_1: u8 = 156;
pub const STRAWBERRY_2: u8 = 157;
pub const CABBAGE_0: u8 = 158;
pub const CABBAGE_1: u8 = 159;
pub const CABBAGE_2: u8 = 160;
// furniture & decor
pub const CHAIR: u8 = 161;
pub const STOOL: u8 = 162;
pub const WARDROBE: u8 = 163;
pub const TABLE_LAMP: u8 = 164;
pub const FLOOR_LAMP: u8 = 165;
pub const CARPET_RED: u8 = 166;
pub const CARPET_BLUE: u8 = 167;
pub const CARPET_GREEN: u8 = 168;
pub const PAINTING: u8 = 169;
// engineering & automation
pub const HOPPER: u8 = 170;
pub const CONVEYOR: u8 = 171;
pub const SPRINKLER: u8 = 172;
pub const HARVESTER: u8 = 173;
pub const TRIAL_ALTAR: u8 = 174;
// redstone & logic 2
pub const REDSTONE_NOT: u8 = 175;
pub const REDSTONE_AND: u8 = 176;
pub const REDSTONE_OR: u8 = 177;
pub const SPIKE_TRAP: u8 = 178;
pub const SPIKE_TRAP_ARMED: u8 = 179;
pub const PROX_SENSOR: u8 = 180;
pub const PROX_SENSOR_ON: u8 = 181;
pub const TOGGLE_OFF: u8 = 182;
pub const TOGGLE_ON: u8 = 183;
// material blocks (graphics & materials)
pub const COPPER_BLOCK: u8 = 184;
pub const OXIDIZED_COPPER: u8 = 185;
pub const BRONZE_BLOCK: u8 = 186;
pub const STEEL_BLOCK: u8 = 187;
pub const MARBLE: u8 = 188;
pub const POLISHED_MARBLE: u8 = 189;
pub const SLATE: u8 = 190;
pub const POLISHED_SLATE: u8 = 191;
pub const CRYSTAL_BLOCK: u8 = 192;
pub const GLOW_CRYSTAL: u8 = 193;
pub const DARK_GLASS: u8 = 194;

const fn air() -> BlockDef {
    BlockDef {
        name: "Air", kind: BlockKind::Air, top: 0, bottom: 0, side: 0,
        solid: false, opaque: false, hardness: -1.0, drop: AIR, replaceable: true,
    }
}
const fn cube(name: &'static str, top: u8, bottom: u8, side: u8, opaque: bool, hardness: f32) -> BlockDef {
    BlockDef {
        name, kind: BlockKind::Cube, top, bottom, side,
        solid: true, opaque, hardness, drop: 0, replaceable: false,
    }
}
const fn plant(name: &'static str, tile: u8, drop: u8) -> BlockDef {
    BlockDef {
        name, kind: BlockKind::Plant, top: tile, bottom: tile, side: tile,
        solid: false, opaque: false, hardness: 0.05, drop, replaceable: true,
    }
}
const fn water() -> BlockDef {
    BlockDef {
        name: "Water", kind: BlockKind::Liquid, top: t::WATER, bottom: t::WATER, side: t::WATER,
        solid: false, opaque: false, hardness: -1.0, drop: AIR, replaceable: true,
    }
}

pub const BLOCK_COUNT: usize = 195;

pub const LAVA_FLOW_MAX: u8 = 4;

const fn flow_water() -> BlockDef {
    BlockDef {
        name: "Water", kind: BlockKind::Liquid, top: t::WATER, bottom: t::WATER, side: t::WATER,
        solid: false, opaque: false, hardness: -1.0, drop: AIR, replaceable: true,
    }
}

const fn lava() -> BlockDef {
    BlockDef {
        name: "Lava", kind: BlockKind::Liquid, top: t::LAVA, bottom: t::LAVA, side: t::LAVA,
        solid: false, opaque: false, hardness: -1.0, drop: AIR, replaceable: false,
    }
}

pub static BLOCKS: [BlockDef; BLOCK_COUNT] = [
    air(),                                                                              // 0
    BlockDef { drop: DIRT, ..cube("Grass Block", t::GRASS_TOP, t::DIRT, t::GRASS_SIDE, true, 0.6) }, // 1
    cube("Dirt", t::DIRT, t::DIRT, t::DIRT, true, 0.5),                                 // 2
    BlockDef { drop: COBBLE, ..cube("Stone", t::STONE, t::STONE, t::STONE, true, 1.5) }, // 3
    cube("Cobblestone", t::COBBLE, t::COBBLE, t::COBBLE, true, 1.6),                    // 4
    cube("Sand", t::SAND, t::SAND, t::SAND, true, 0.5),                                 // 5
    BlockDef { drop: SANDSTONE, ..cube("Sandstone", t::SANDSTONE_TOP, t::SANDSTONE_TOP, t::SANDSTONE_SIDE, true, 0.8) }, // 6
    cube("Gravel", t::GRAVEL, t::GRAVEL, t::GRAVEL, true, 0.6),                         // 7
    BlockDef { drop: OAK_LOG, ..cube("Oak Log", t::LOG_TOP, t::LOG_TOP, t::LOG_SIDE, true, 1.0) }, // 8
    BlockDef { drop: OAK_LEAVES, ..cube("Oak Leaves", t::LEAVES, t::LEAVES, t::LEAVES, false, 0.2) }, // 9
    cube("Oak Planks", t::PLANKS, t::PLANKS, t::PLANKS, true, 1.0),                     // 10
    BlockDef { drop: BIRCH_LOG, ..cube("Birch Log", t::BIRCH_TOP, t::BIRCH_TOP, t::BIRCH_SIDE, true, 1.0) }, // 11
    BlockDef { drop: BIRCH_LEAVES, ..cube("Birch Leaves", t::BIRCH_LEAVES, t::BIRCH_LEAVES, t::BIRCH_LEAVES, false, 0.2) }, // 12
    water(),                                                                            // 13
    cube("Glass", t::GLASS, t::GLASS, t::GLASS, false, 0.3),                            // 14
    cube("Snow Block", t::SNOW, t::SNOW, t::SNOW, true, 0.4),                           // 15
    cube("Ice", t::ICE, t::ICE, t::ICE, true, 0.5),                                     // 16
    BlockDef { drop: AIR, ..cube("Bedrock", t::BEDROCK, t::BEDROCK, t::BEDROCK, true, -1.0) }, // 17
    BlockDef { drop: COAL_ORE, ..cube("Coal Ore", t::COAL_ORE, t::COAL_ORE, t::COAL_ORE, true, 2.0) }, // 18
    BlockDef { drop: IRON_ORE, ..cube("Iron Ore", t::IRON_ORE, t::IRON_ORE, t::IRON_ORE, true, 2.2) }, // 19
    BlockDef { drop: GOLD_ORE, ..cube("Gold Ore", t::GOLD_ORE, t::GOLD_ORE, t::GOLD_ORE, true, 2.4) }, // 20
    BlockDef { drop: DIAMOND_ORE, ..cube("Diamond Ore", t::DIAMOND_ORE, t::DIAMOND_ORE, t::DIAMOND_ORE, true, 2.6) }, // 21
    cube("Bricks", t::BRICKS, t::BRICKS, t::BRICKS, true, 1.6),                         // 22
    cube("Stone Bricks", t::STONE_BRICKS, t::STONE_BRICKS, t::STONE_BRICKS, true, 1.5), // 23
    BlockDef { drop: CRAFTING_TABLE, ..cube("Crafting Table", t::CRAFT_TOP, t::PLANKS, t::CRAFT_SIDE, true, 1.2) }, // 24
    BlockDef { drop: FURNACE, ..cube("Furnace", t::FURNACE_TOP, t::FURNACE_TOP, t::FURNACE_SIDE, true, 1.8) }, // 25 (front handled via side below)
    cube("Bookshelf", t::PLANKS, t::PLANKS, t::BOOKSHELF, true, 0.8),                   // 26
    plant("Tall Grass", t::TALL_GRASS, AIR),                                            // 27
    plant("Poppy", t::POPPY, POPPY),                                                    // 28
    plant("Dandelion", t::DANDELION, DANDELION),                                        // 29
    BlockDef { drop: CACTUS, ..cube("Cactus", t::CACTUS_TOP, t::CACTUS_TOP, t::CACTUS_SIDE, true, 0.4) }, // 30
    plant("Dead Bush", t::DEAD_BUSH, AIR),                                              // 31
    cube("Obsidian", t::OBSIDIAN, t::OBSIDIAN, t::OBSIDIAN, true, 4.0),                 // 32
    BlockDef { drop: WOOL_WHITE, ..cube("White Wool", t::WOOL_WHITE, t::WOOL_WHITE, t::WOOL_WHITE, true, 0.5) }, // 33
    BlockDef { drop: WOOL_RED, ..cube("Red Wool", t::WOOL_WHITE + 1, t::WOOL_WHITE + 1, t::WOOL_WHITE + 1, true, 0.5) }, // 34
    BlockDef { drop: WOOL_ORANGE, ..cube("Orange Wool", t::WOOL_WHITE + 2, t::WOOL_WHITE + 2, t::WOOL_WHITE + 2, true, 0.5) }, // 35
    BlockDef { drop: WOOL_YELLOW, ..cube("Yellow Wool", t::WOOL_WHITE + 3, t::WOOL_WHITE + 3, t::WOOL_WHITE + 3, true, 0.5) }, // 36
    BlockDef { drop: WOOL_GREEN, ..cube("Green Wool", t::WOOL_WHITE + 4, t::WOOL_WHITE + 4, t::WOOL_WHITE + 4, true, 0.5) }, // 37
    BlockDef { drop: WOOL_BLUE, ..cube("Blue Wool", t::WOOL_WHITE + 5, t::WOOL_WHITE + 5, t::WOOL_WHITE + 5, true, 0.5) }, // 38
    BlockDef { drop: WOOL_PURPLE, ..cube("Purple Wool", t::WOOL_WHITE + 6, t::WOOL_WHITE + 6, t::WOOL_WHITE + 6, true, 0.5) }, // 39
    BlockDef { drop: WOOL_BLACK, ..cube("Black Wool", t::WOOL_WHITE + 7, t::WOOL_WHITE + 7, t::WOOL_WHITE + 7, true, 0.5) }, // 40
    cube("Red Sand", t::RED_SAND, t::RED_SAND, t::RED_SAND, true, 0.5),                 // 41
    cube("White Terracotta", t::TERRA_WHITE, t::TERRA_WHITE, t::TERRA_WHITE, true, 1.25), // 42
    cube("Orange Terracotta", t::TERRA_ORANGE, t::TERRA_ORANGE, t::TERRA_ORANGE, true, 1.25), // 43
    cube("Yellow Terracotta", t::TERRA_YELLOW, t::TERRA_YELLOW, t::TERRA_YELLOW, true, 1.25), // 44
    BlockDef { drop: TERRA_RED, ..cube("Red Terracotta", t::TERRA_RED, t::TERRA_RED, t::TERRA_RED, true, 1.25) }, // 45
    cube("Brown Terracotta", t::TERRA_BROWN, t::TERRA_BROWN, t::TERRA_BROWN, true, 1.25), // 46
    BlockDef { drop: CHERRY_LOG, ..cube("Cherry Log", t::CHERRY_TOP, t::CHERRY_TOP, t::CHERRY_SIDE, true, 1.0) }, // 47
    BlockDef { drop: CHERRY_LEAVES, ..cube("Cherry Leaves", t::CHERRY_LEAVES, t::CHERRY_LEAVES, t::CHERRY_LEAVES, false, 0.2) }, // 48
    BlockDef { drop: JUNGLE_LOG, ..cube("Jungle Log", t::JUNGLE_TOP, t::JUNGLE_TOP, t::JUNGLE_SIDE, true, 1.0) }, // 49
    BlockDef { drop: JUNGLE_LEAVES, ..cube("Jungle Leaves", t::JUNGLE_LEAVES, t::JUNGLE_LEAVES, t::JUNGLE_LEAVES, false, 0.2) }, // 50
    BlockDef { drop: ACACIA_LEAVES, ..cube("Acacia Leaves", t::ACACIA_LEAVES, t::ACACIA_LEAVES, t::ACACIA_LEAVES, false, 0.2) }, // 51
    plant("Dry Grass", t::DRY_GRASS, AIR),                                              // 52
    plant("Fern", t::FERN, AIR),                                                        // 53
    BlockDef { drop: PODZOL, ..cube("Podzol", t::PODZOL_TOP, t::DIRT, t::PODZOL_SIDE, true, 0.5) }, // 54
    cube("Block of Gold", t::GOLD_BLOCK, t::GOLD_BLOCK, t::GOLD_BLOCK, true, 2.0),      // 55
    BlockDef { drop: SAVANNA_GRASS, ..cube("Savanna Grass", t::SAVANNA_TOP, t::DIRT, t::SAVANNA_SIDE, true, 0.6) }, // 56
    flow_water(), // 57 FLOW1
    flow_water(), // 58 FLOW2
    flow_water(), // 59 FLOW3
    flow_water(), // 60 FLOW4
    flow_water(), // 61 FLOW5
    flow_water(), // 62 FLOW6
    flow_water(), // 63 FLOW7
    flow_water(), // 64 FALLING_WATER
    BlockDef { drop: CHEST, ..cube("Chest", t::CHEST_TOP, t::CHEST_TOP, t::CHEST_SIDE, true, 1.3) }, // 65
    BlockDef { drop: DIRT, ..cube("Farmland", t::FARMLAND_TOP, t::DIRT, t::DIRT, true, 0.5) },       // 66
    BlockDef { drop: MOSSY_COBBLE, ..cube("Mossy Cobblestone", t::MOSSY_COBBLE, t::MOSSY_COBBLE, t::MOSSY_COBBLE, true, 1.6) }, // 67
    BlockDef { drop: AIR, ..cube("Monster Spawner", t::SPAWNER, t::SPAWNER, t::SPAWNER, true, 3.0) }, // 68 (drops nothing)
    plant("Stalagmite", t::STALAGMITE, AIR),                                             // 69
    plant("Stalactite", t::STALACTITE, AIR),                                             // 70
    plant("Glow Mushroom", t::GLOW_MUSHROOM, GLOW_MUSHROOM),                             // 71
    plant("Cave Mushroom", t::CAVE_MUSHROOM, CAVE_MUSHROOM),                             // 72
    plant("Cave Moss", t::CAVE_MOSS, CAVE_MOSS),                                         // 73
    plant("Torch", t::TORCH, TORCH),                                                     // 74
    lava(), // 75 LAVA
    lava(), // 76 LAVA_FLOW1
    lava(), // 77 LAVA_FLOW2
    lava(), // 78 LAVA_FLOW3
    lava(), // 79 LAVA_FLOW4
    lava(), // 80 LAVA_FALLING
    BlockDef { drop: REDSTONE_ORE, ..cube("Redstone Ore", t::REDSTONE_ORE, t::REDSTONE_ORE, t::REDSTONE_ORE, true, 3.0) }, // 81
    plant("Redstone Dust", t::REDSTONE_WIRE, REDSTONE_WIRE),                              // 82
    plant("Redstone Torch", t::REDSTONE_TORCH, REDSTONE_TORCH),                           // 83
    plant("Lever", t::LEVER, LEVER),                                                      // 84
    BlockDef { drop: REDSTONE_LAMP_OFF, ..cube("Redstone Lamp", t::REDSTONE_LAMP_OFF, t::REDSTONE_LAMP_OFF, t::REDSTONE_LAMP_OFF, true, 0.3) }, // 85
    BlockDef { drop: REDSTONE_LAMP_OFF, ..cube("Redstone Lamp", t::REDSTONE_LAMP_ON, t::REDSTONE_LAMP_ON, t::REDSTONE_LAMP_ON, true, 0.3) },   // 86
    BlockDef { drop: DOOR_CLOSED, ..cube("Door", t::DOOR_CLOSED, t::DOOR_CLOSED, t::DOOR_CLOSED, true, 1.2) }, // 87
    BlockDef { drop: DOOR_CLOSED, ..plant("Open Door", t::DOOR_OPEN, DOOR_CLOSED) },      // 88
    BlockDef { drop: NETHERRACK, ..cube("Netherrack", t::NETHERRACK, t::NETHERRACK, t::NETHERRACK, true, 0.6) }, // 89
    BlockDef { drop: SOUL_SAND, ..cube("Soul Sand", t::SOUL_SAND, t::SOUL_SAND, t::SOUL_SAND, true, 0.6) },       // 90
    BlockDef { drop: GLOWSTONE, ..cube("Glowstone", t::GLOWSTONE, t::GLOWSTONE, t::GLOWSTONE, true, 0.4) },       // 91
    BlockDef { drop: NETHER_BRICK, ..cube("Nether Brick", t::NETHER_BRICK, t::NETHER_BRICK, t::NETHER_BRICK, true, 1.5) }, // 92
    BlockDef { drop: NETHER_QUARTZ_ORE, ..cube("Nether Quartz Ore", t::NETHER_QUARTZ_ORE, t::NETHER_QUARTZ_ORE, t::NETHER_QUARTZ_ORE, true, 1.2) }, // 93
    BlockDef {
        name: "Nether Portal",
        kind: BlockKind::Plant,
        top: t::NETHER_PORTAL,
        bottom: t::NETHER_PORTAL,
        side: t::NETHER_PORTAL,
        solid: false,
        opaque: false,
        hardness: -1.0,
        drop: AIR,
        replaceable: false,
    }, // 94
    BlockDef { drop: PISTON, ..cube("Piston", t::PISTON, t::PISTON, t::PISTON, true, 1.5) },                    // 95
    BlockDef { drop: STICKY_PISTON, ..cube("Sticky Piston", t::STICKY_PISTON, t::STICKY_PISTON, t::STICKY_PISTON, true, 1.5) }, // 96
    BlockDef { drop: AIR, ..cube("Piston Head", t::PISTON_HEAD, t::PISTON_HEAD, t::PISTON_HEAD, true, 1.5) },    // 97
    BlockDef { drop: PRESSURE_PLATE_OFF, ..plant("Pressure Plate", t::PRESSURE_PLATE_OFF, PRESSURE_PLATE_OFF) }, // 98
    BlockDef { drop: PRESSURE_PLATE_OFF, ..plant("Pressure Plate", t::PRESSURE_PLATE_ON, PRESSURE_PLATE_OFF) },  // 99
    BlockDef { drop: REPEATER_OFF, ..plant("Repeater", t::REPEATER_OFF, REPEATER_OFF) },                        // 100
    BlockDef { drop: REPEATER_OFF, ..plant("Repeater", t::REPEATER_ON, REPEATER_OFF) },                         // 101
    BlockDef {
        name: "Fire",
        kind: BlockKind::Plant,
        top: t::FIRE,
        bottom: t::FIRE,
        side: t::FIRE,
        solid: false,
        opaque: false,
        hardness: 0.0,
        drop: AIR,
        replaceable: false,
    }, // 102
    BlockDef { drop: TNT, ..cube("TNT", t::TNT, t::TNT, t::TNT, true, 0.1) },                                       // 103
    BlockDef { drop: TNT, ..cube("TNT", t::TNT_ARMED, t::TNT_ARMED, t::TNT_ARMED, true, 0.1) },                     // 104
    BlockDef { drop: OBSERVER, ..cube("Observer", t::OBSERVER, t::OBSERVER, t::OBSERVER, true, 1.2) },              // 105
    BlockDef { drop: OBSERVER, ..cube("Observer", t::OBSERVER_ON, t::OBSERVER_ON, t::OBSERVER_ON, true, 1.2) },     // 106
    plant("Bamboo", t::BAMBOO, BAMBOO),                                                  // 107
    BlockDef { drop: MUD, ..cube("Mud", t::MUD, t::MUD, t::MUD, true, 0.5) },             // 108
    BlockDef { drop: MUSHROOM_STEM, ..cube("Mushroom Stem", t::MUSHROOM_STEM, t::MUSHROOM_STEM, t::MUSHROOM_STEM, true, 0.4) }, // 109
    BlockDef { drop: MUSHROOM_CAP_RED, ..cube("Red Mushroom Block", t::MUSHROOM_CAP_RED, t::MUSHROOM_CAP_RED, t::MUSHROOM_CAP_RED, true, 0.4) }, // 110
    BlockDef { drop: MUSHROOM_CAP_BROWN, ..cube("Brown Mushroom Block", t::MUSHROOM_CAP_BROWN, t::MUSHROOM_CAP_BROWN, t::MUSHROOM_CAP_BROWN, true, 0.4) }, // 111
    BlockDef { drop: GEODE_SHELL, ..cube("Geode Shell", t::GEODE_SHELL, t::GEODE_SHELL, t::GEODE_SHELL, true, 1.8) }, // 112
    BlockDef { drop: AMETHYST_BLOCK, ..cube("Block of Amethyst", t::AMETHYST_BLOCK, t::AMETHYST_BLOCK, t::AMETHYST_BLOCK, true, 1.5) }, // 113
    BlockDef { drop: PRISMARINE, ..cube("Prismarine", t::PRISMARINE, t::PRISMARINE, t::PRISMARINE, true, 1.5) },          // 114
    BlockDef { drop: SEA_LANTERN, ..cube("Sea Lantern", t::SEA_LANTERN, t::SEA_LANTERN, t::SEA_LANTERN, true, 0.3) },    // 115
    BlockDef { drop: COPPER_ORE, ..cube("Copper Ore", t::COPPER_ORE, t::COPPER_ORE, t::COPPER_ORE, true, 2.2) },           // 116
    plant("Rope Ladder", t::ROPE_LADDER, ROPE_LADDER),                                                                    // 117
    BlockDef { drop: OAK_STAIRS, ..cube("Oak Stairs", t::OAK_STAIRS, t::PLANKS, t::OAK_STAIRS, true, 1.0) },          // 118
    BlockDef { drop: OAK_SLAB, ..cube("Oak Slab", t::OAK_SLAB, t::OAK_SLAB, t::OAK_SLAB, true, 0.8) },                    // 119
    BlockDef { drop: OAK_FENCE, ..cube("Oak Fence", t::OAK_FENCE, t::OAK_FENCE, t::OAK_FENCE, true, 0.6) },               // 120
    BlockDef { drop: OAK_TRAPDOOR, ..cube("Oak Trapdoor", t::OAK_TRAPDOOR, t::OAK_TRAPDOOR, t::OAK_TRAPDOOR, true, 0.7) },// 121
    BlockDef { drop: GLASS_PANE, ..cube("Glass Pane", t::GLASS_PANE, t::GLASS_PANE, t::GLASS_PANE, false, 0.3) },          // 122
    BlockDef { drop: BARREL, ..cube("Barrel", t::BARREL, t::BARREL, t::BARREL, true, 0.9) },                              // 123
    BlockDef { drop: TABLE, ..cube("Table", t::TABLE, t::PLANKS, t::TABLE, true, 0.8) },                              // 124
    BlockDef { drop: DIRT, ..cube("Mycelium", t::MYCELIUM_TOP, t::DIRT, t::MYCELIUM_SIDE, true, 0.6) },                 // 125
    plant("Kelp", t::KELP, KELP),                                                                                          // 126
    plant("Seagrass", t::SEAGRASS, SEAGRASS),                                                                              // 127
    plant("Bluebell", t::BLUE_FLOWER, BLUE_FLOWER),                                                                        // 128
    plant("White Daisy", t::WHITE_FLOWER, WHITE_FLOWER),                                                                   // 129
    BlockDef { drop: AUTUMN_LOG, ..cube("Autumn Log", t::AUTUMN_LOG_TOP, t::AUTUMN_LOG_TOP, t::AUTUMN_LOG_SIDE, true, 1.0) }, // 130
    BlockDef { drop: AUTUMN_LEAVES, ..cube("Autumn Leaves", t::AUTUMN_LEAVES, t::AUTUMN_LEAVES, t::AUTUMN_LEAVES, false, 0.2) }, // 131
    BlockDef { drop: BREWING_STAND, ..cube("Brewing Stand", t::CRAFT_TOP, t::FURNACE_SIDE, t::FURNACE_SIDE, true, 1.2) }, // 132
    BlockDef { drop: END_STONE, ..cube("End Stone", t::END_STONE, t::END_STONE, t::END_STONE, true, 1.8) },                 // 133
    BlockDef { drop: END_PORTAL_FRAME, ..cube("End Portal Frame", t::END_STONE, t::END_STONE, t::END_STONE, true, -1.0) },  // 134
    BlockDef { name: "End Portal", kind: BlockKind::Plant, top: t::END_PORTAL, bottom: t::END_PORTAL, side: t::END_PORTAL, solid: false, opaque: false, hardness: -1.0, drop: AIR, replaceable: true }, // 135
    BlockDef { name: "Rails", kind: BlockKind::Cube, top: t::RAILS, bottom: t::RAILS, side: t::RAILS, solid: false, opaque: false, hardness: 0.4, drop: RAILS, replaceable: false }, // 136
    BlockDef { drop: ANVIL, ..cube("Anvil", t::OBSIDIAN, t::OBSIDIAN, t::STONE_BRICKS, true, 3.5) }, // 137
    BlockDef { drop: QUEST_BOARD, ..cube("Quest Board", t::PLANKS, t::PLANKS, t::BOOKSHELF, true, 1.2) }, // 138
    BlockDef { drop: AETHER_STONE, ..cube("Aether Stone", t::END_STONE, t::END_STONE, t::END_STONE, true, 1.4) }, // 139
    BlockDef { drop: AETHER_GRASS, ..cube("Aether Grass", t::SAVANNA_TOP, t::END_STONE, t::SAVANNA_SIDE, true, 0.6) }, // 140
    BlockDef { drop: AETHER_ORE, ..cube("Aether Ore", t::DIAMOND_ORE, t::END_STONE, t::DIAMOND_ORE, true, 2.4) }, // 141
    BlockDef { name: "Aether Portal", kind: BlockKind::Plant, top: t::END_PORTAL, bottom: t::END_PORTAL, side: t::END_PORTAL, solid: false, opaque: false, hardness: -1.0, drop: AIR, replaceable: true }, // 142
    plant("Wheat Sprouts", t::TALL_GRASS, AIR),      // 143
    plant("Wheat Stalks", t::FERN, AIR),             // 144
    plant("Ripe Wheat", t::DRY_GRASS, AIR),          // 145
    plant("Carrot Sprouts", t::TALL_GRASS, AIR),     // 146
    plant("Carrot Tops", t::FERN, AIR),              // 147
    plant("Ripe Carrots", t::WHITE_FLOWER, AIR),     // 148
    plant("Potato Sprouts", t::TALL_GRASS, AIR),     // 149
    plant("Potato Plants", t::FERN, AIR),            // 150
    plant("Flowering Potatoes", t::BLUE_FLOWER, AIR), // 151
    plant("Tomato Sprouts", t::FERN, AIR),           // 152
    plant("Tomato Vines", t::TALL_GRASS, AIR),       // 153
    plant("Ripe Tomatoes", t::POPPY, AIR),           // 154
    plant("Strawberry Sprouts", t::TALL_GRASS, AIR), // 155
    plant("Strawberry Plants", t::FERN, AIR),        // 156
    plant("Ripe Strawberries", t::POPPY, AIR),       // 157
    plant("Cabbage Sprouts", t::FERN, AIR),          // 158
    plant("Cabbage Leaves", t::TALL_GRASS, AIR),     // 159
    plant("Ripe Cabbage", t::LEAVES, AIR),           // 160
    BlockDef { drop: CHAIR, ..cube("Chair", t::PLANKS, t::PLANKS, t::PLANKS, true, 0.6) }, // 161
    BlockDef { drop: STOOL, ..cube("Stool", t::PLANKS, t::PLANKS, t::PLANKS, true, 0.5) }, // 162
    BlockDef { drop: WARDROBE, ..cube("Wardrobe", t::PLANKS, t::PLANKS, t::PLANKS, true, 1.0) }, // 163
    BlockDef { drop: TABLE_LAMP, ..cube("Table Lamp", t::LANTERN, t::IRON_INGOT, t::IRON_INGOT, true, 0.5) }, // 164
    BlockDef { drop: FLOOR_LAMP, ..cube("Floor Lamp", t::LANTERN, t::IRON_INGOT, t::IRON_INGOT, true, 0.6) }, // 165
    BlockDef { drop: CARPET_RED, ..cube("Red Carpet", t::WOOL_WHITE + 1, t::WOOL_WHITE + 1, t::WOOL_WHITE + 1, true, 0.3) }, // 166
    BlockDef { drop: CARPET_BLUE, ..cube("Blue Carpet", t::WOOL_WHITE + 5, t::WOOL_WHITE + 5, t::WOOL_WHITE + 5, true, 0.3) }, // 167
    BlockDef { drop: CARPET_GREEN, ..cube("Green Carpet", t::WOOL_WHITE + 4, t::WOOL_WHITE + 4, t::WOOL_WHITE + 4, true, 0.3) }, // 168
    BlockDef { drop: PAINTING, ..cube("Painting", t::GOLD_BLOCK, t::GOLD_BLOCK, t::AUTUMN_LEAVES, true, 0.4) }, // 169
    BlockDef { drop: HOPPER, ..cube("Hopper", t::IRON_INGOT, t::IRON_INGOT, t::IRON_INGOT, true, 1.2) }, // 170
    BlockDef { drop: CONVEYOR, ..cube("Conveyor Belt", t::RAILS, t::IRON_INGOT, t::PLANKS, true, 0.8) }, // 171
    BlockDef { drop: SPRINKLER, ..cube("Sprinkler", t::BUCKET, t::IRON_INGOT, t::IRON_INGOT, true, 0.8) }, // 172
    BlockDef { drop: HARVESTER, ..cube("Harvester", t::IRON_INGOT, t::IRON_INGOT, t::PLANKS, true, 1.0) }, // 173
    BlockDef { drop: TRIAL_ALTAR, ..cube("Trial Altar", t::OBSIDIAN, t::OBSIDIAN, t::STONE_BRICKS, true, 2.5) }, // 174
    BlockDef { drop: REDSTONE_NOT, ..cube("NOT Gate", t::REDSTONE_TORCH, t::STONE_BRICKS, t::STONE_BRICKS, true, 0.5) }, // 175
    BlockDef { drop: REDSTONE_AND, ..cube("AND Gate", t::REPEATER_OFF, t::STONE_BRICKS, t::STONE_BRICKS, true, 0.5) }, // 176
    BlockDef { drop: REDSTONE_OR, ..cube("OR Gate", t::REPEATER_ON, t::STONE_BRICKS, t::STONE_BRICKS, true, 0.5) }, // 177
    BlockDef { drop: SPIKE_TRAP, ..cube("Spike Trap", t::IRON_INGOT, t::STONE_BRICKS, t::STONE_BRICKS, true, 0.5) }, // 178
    BlockDef { drop: SPIKE_TRAP, ..cube("Armed Spike Trap", t::IRON_INGOT, t::STONE_BRICKS, t::STONE_BRICKS, true, 0.5) }, // 179
    BlockDef { drop: PROX_SENSOR, ..cube("Proximity Sensor", t::OBSERVER, t::STONE_BRICKS, t::STONE_BRICKS, true, 0.6) }, // 180
    BlockDef { drop: PROX_SENSOR, ..cube("Active Proximity Sensor", t::REDSTONE_LAMP_ON, t::STONE_BRICKS, t::STONE_BRICKS, true, 0.6) }, // 181
    BlockDef { drop: TOGGLE_OFF, ..cube("Toggle Switch", t::LEVER, t::STONE_BRICKS, t::STONE_BRICKS, true, 0.5) }, // 182
    BlockDef { drop: TOGGLE_OFF, ..cube("Toggle Switch (On)", t::REDSTONE_LAMP_ON, t::STONE_BRICKS, t::STONE_BRICKS, true, 0.5) }, // 183
    BlockDef { drop: COPPER_BLOCK, ..cube("Block of Copper", t::COPPER_BLOCK, t::COPPER_BLOCK, t::COPPER_BLOCK, true, 2.0) }, // 184
    BlockDef { drop: OXIDIZED_COPPER, ..cube("Oxidized Copper", t::OXIDIZED_COPPER, t::OXIDIZED_COPPER, t::OXIDIZED_COPPER, true, 2.0) }, // 185
    BlockDef { drop: BRONZE_BLOCK, ..cube("Block of Bronze", t::BRONZE_BLOCK, t::BRONZE_BLOCK, t::BRONZE_BLOCK, true, 2.2) }, // 186
    BlockDef { drop: STEEL_BLOCK, ..cube("Block of Steel", t::STEEL_BLOCK, t::STEEL_BLOCK, t::STEEL_BLOCK, true, 2.8) }, // 187
    BlockDef { drop: MARBLE, ..cube("Marble", t::MARBLE, t::MARBLE, t::MARBLE, true, 1.6) }, // 188
    BlockDef { drop: POLISHED_MARBLE, ..cube("Polished Marble", t::POLISHED_MARBLE, t::POLISHED_MARBLE, t::POLISHED_MARBLE, true, 1.6) }, // 189
    BlockDef { drop: SLATE, ..cube("Slate", t::SLATE, t::SLATE, t::SLATE, true, 1.8) }, // 190
    BlockDef { drop: POLISHED_SLATE, ..cube("Polished Slate", t::POLISHED_SLATE, t::POLISHED_SLATE, t::POLISHED_SLATE, true, 1.8) }, // 191
    BlockDef { drop: CRYSTAL_BLOCK, ..cube("Crystal Block", t::CRYSTAL_BLOCK, t::CRYSTAL_BLOCK, t::CRYSTAL_BLOCK, true, 1.2) }, // 192
    BlockDef { drop: GLOW_CRYSTAL, ..cube("Glow Crystal", t::GLOW_CRYSTAL, t::GLOW_CRYSTAL, t::GLOW_CRYSTAL, true, 1.2) }, // 193
    BlockDef { drop: DARK_GLASS, ..cube("Dark Glass", t::DARK_GLASS, t::DARK_GLASS, t::DARK_GLASS, true, 0.5) }, // 194
];

/// First id reserved for dynamic data-driven mod blocks (max 5: 195..199).
pub const MOD_BLOCK_BASE: u8 = 195;
pub const MOD_BLOCK_COUNT: u8 = 5;

/// True for any crop plant block (sprout/growing/ripe).
#[inline]
pub fn is_crop(id: u8) -> bool {
    (WHEAT_0..=CABBAGE_2).contains(&id)
}

/// Growth stage 0 (sprout), 1 (growing) or 2 (ripe). 255 for non-crops.
#[inline]
pub fn crop_stage(id: u8) -> u8 {
    if is_crop(id) {
        (id - WHEAT_0) % 3
    } else {
        255
    }
}

/// First stage block of the same crop (WHEAT_0 / CARROT_0 / POTATO_0 / TOMATO_0).
#[inline]
pub fn crop_base(id: u8) -> u8 {
    WHEAT_0 + ((id - WHEAT_0) / 3) * 3
}

/// Next growth stage, or None when the crop is already ripe.
#[inline]
pub fn crop_next(id: u8) -> Option<u8> {
    if is_crop(id) && crop_stage(id) < 2 {
        Some(id + 1)
    } else {
        None
    }
}

#[inline]
pub fn def(id: u8) -> &'static BlockDef {
    if id >= MOD_BLOCK_BASE {
        if let Some(d) = crate::mods::mod_block_def(id) {
            return d;
        }
        return &BLOCKS[0];
    }
    &BLOCKS[(id as usize).min(BLOCK_COUNT - 1)]
}

#[inline]
pub fn is_solid(id: u8) -> bool {
    def(id).solid
}

#[inline]
pub fn is_opaque(id: u8) -> bool {
    def(id).opaque
}

#[inline]
pub fn is_plant(id: u8) -> bool {
    def(id).kind == BlockKind::Plant
}

#[inline]
pub fn is_liquid(id: u8) -> bool {
    def(id).kind == BlockKind::Liquid
}

#[inline]
pub fn is_water(id: u8) -> bool {
    id == WATER || (FLOW1..=FALLING_WATER).contains(&id)
}

/// 0 for a water source, 1..=7 for horizontal flow (7 also used for falling water).
#[inline]
pub fn water_level(id: u8) -> Option<u8> {
    match id {
        WATER => Some(0),
        FLOW1..=FLOW7 => Some(id - FLOW1 + 1),
        FALLING_WATER => Some(7),
        _ => None,
    }
}

/// Flowing water block for a level 1..=7.
#[inline]
pub fn flow_block(level: u8) -> u8 {
    FLOW1 + (level.clamp(1, 7) - 1)
}

#[inline]
pub fn is_lava(id: u8) -> bool {
    id == LAVA || (LAVA_FLOW1..=LAVA_FALLING).contains(&id)
}

/// 0 for a lava source, 1..=4 for horizontal flow (4 also used for falling lava).
#[inline]
pub fn lava_level(id: u8) -> Option<u8> {
    match id {
        LAVA => Some(0),
        LAVA_FLOW1..=LAVA_FLOW4 => Some(id - LAVA_FLOW1 + 1),
        LAVA_FALLING => Some(LAVA_FLOW_MAX),
        _ => None,
    }
}

/// Flowing lava block for a level 1..=4.
#[inline]
pub fn flow_lava(level: u8) -> u8 {
    LAVA_FLOW1 + (level.clamp(1, LAVA_FLOW_MAX) - 1)
}

/// Blocks that catch fire and are consumed by it.
#[inline]
pub fn is_flammable(id: u8) -> bool {
    matches!(
        id,
        OAK_LOG
            | BIRCH_LOG
            | CHERRY_LOG
            | JUNGLE_LOG
            | OAK_PLANKS
            | BOOKSHELF
            | CRAFTING_TABLE
            | CHEST
            | OAK_LEAVES
            | BIRCH_LEAVES
            | CHERRY_LEAVES
            | JUNGLE_LEAVES
            | ACACIA_LEAVES
            | WOOL_WHITE
            | DOOR_CLOSED
    ) || (WOOL_WHITE..=WOOL_BLACK).contains(&id)
        || (id != FIRE && def(id).kind == BlockKind::Plant)
}

#[inline]
pub fn is_redstone_dust(id: u8) -> bool {
    id == REDSTONE_WIRE
}

/// Blocks that take part in the redstone network (dust, sources, receivers).
#[inline]
pub fn is_redstone_component(id: u8) -> bool {
    matches!(
        id,
        REDSTONE_WIRE
            | REDSTONE_TORCH
            | LEVER
            | REDSTONE_LAMP_OFF
            | REDSTONE_LAMP_ON
            | DOOR_CLOSED
            | DOOR_OPEN
            | PISTON
            | STICKY_PISTON
            | PRESSURE_PLATE_OFF
            | PRESSURE_PLATE_ON
            | REPEATER_OFF
            | REPEATER_ON
            | TNT
            | TNT_ARMED
            | OBSERVER
            | OBSERVER_ON
            | REDSTONE_NOT
            | REDSTONE_AND
            | REDSTONE_OR
            | SPIKE_TRAP
            | SPIKE_TRAP_ARMED
            | PROX_SENSOR
            | PROX_SENSOR_ON
            | TOGGLE_OFF
            | TOGGLE_ON
    )
}

/// Blocks the player can select in the inventory.
pub fn placeable() -> Vec<u8> {
    let mod_ids = MOD_BLOCK_BASE..MOD_BLOCK_BASE + MOD_BLOCK_COUNT;
    (1..BLOCK_COUNT as u8).chain(mod_ids)
        .filter(|&id| {
            // mod block slots only exist when a mod actually registered a block there
            if id >= MOD_BLOCK_BASE && crate::mods::mod_block_def(id).is_none() {
                return false;
            }
            id != BEDROCK
                && id != SPAWNER
                && id != REDSTONE_LAMP_ON
                && id != DOOR_OPEN
                && id != NETHER_PORTAL
                && id != PISTON_HEAD
                && id != FIRE
                && id != TNT_ARMED
                && id != OBSERVER_ON
                && id != SPIKE_TRAP_ARMED
                && id != PROX_SENSOR_ON
                && id != TOGGLE_ON
                && def(id).kind != BlockKind::Liquid
        })
        .collect()
}

/// Front face tile override (furnace and chest have a distinct front on +Z / -Z).
pub fn side_tile(id: u8, facing_pos_z: bool) -> u8 {
    if facing_pos_z {
        if id == FURNACE {
            return t::FURNACE_FRONT;
        }
        if id == CHEST {
            return t::CHEST_FRONT;
        }
    }
    def(id).side
}
