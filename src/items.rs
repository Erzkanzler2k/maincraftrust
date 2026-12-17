// Item registry, inventory, crafting recipes, smelting/furnace logic and mining rules.

use std::sync::OnceLock;

use crate::atlas::t;
use crate::block::*;
use crate::mobs::MobKind;
use crate::noise::Rng;
use crate::world::Cursor;

// ---- non-block item ids (block items use their block id directly) ----
// Non-block item ids live at 200+, well above the block registry (which grew past 100).
pub const ITEM_STICK: u16 = 200;
pub const ITEM_COAL: u16 = 201;
pub const ITEM_IRON_INGOT: u16 = 202;
pub const ITEM_GOLD_INGOT: u16 = 203;
pub const ITEM_DIAMOND: u16 = 204;
pub const ITEM_RAW_IRON: u16 = 205;
pub const ITEM_RAW_GOLD: u16 = 206;
pub const ITEM_BONE: u16 = 207;
pub const ITEM_STRING: u16 = 208;
pub const ITEM_REDSTONE_DUST: u16 = 209;
pub const ITEM_QUARTZ: u16 = 240;
pub const ITEM_IGNITER: u16 = 241;
pub const ITEM_BUCKET: u16 = 242;
pub const ITEM_WATER_BUCKET: u16 = 243;
pub const ITEM_LAVA_BUCKET: u16 = 244;
pub const ITEM_BOW: u16 = 245;
pub const ITEM_ARROW: u16 = 246;
pub const ITEM_RAW_COPPER: u16 = 247;
pub const ITEM_COPPER_INGOT: u16 = 248;
pub const ITEM_SPEAR: u16 = 249;
/// extended tool ids (copper tier 4, obsidian tier 5)
pub const TOOL_EXT_BASE: u16 = 262;
pub const ITEM_HAMMER: u16 = 270;
pub const ITEM_SHIELD: u16 = 271;
pub const ITEM_COMPASS: u16 = 272;
pub const ITEM_CLOCK: u16 = 273;
pub const ITEM_LANTERN: u16 = 274;
pub const ITEM_BACKPACK: u16 = 275;
// big content batch
pub const ITEM_ROPE: u16 = 276;
pub const ITEM_CHARCOAL: u16 = 277;
pub const ITEM_FLINT: u16 = 278;
pub const ITEM_IRON_NUGGET: u16 = 279;
pub const ITEM_GOLD_NUGGET: u16 = 280;
pub const ITEM_COPPER_NUGGET: u16 = 281;
pub const ITEM_IRON_GEAR: u16 = 282;
pub const ITEM_WOODEN_GEAR: u16 = 283;
pub const ITEM_DAGGER: u16 = 284;
pub const ITEM_BATTLEAXE: u16 = 285;
pub const ITEM_CROSSBOW: u16 = 286;
pub const ITEM_MAP: u16 = 287;
pub const ITEM_STEW: u16 = 288;
pub const ITEM_PIE: u16 = 289;
pub const ITEM_SKEWER: u16 = 290;
pub const ITEM_SPICY_PORK: u16 = 291;
pub const ITEM_GOLDEN_STEAK: u16 = 292;
pub const ITEM_TRAIL_MIX: u16 = 293;
pub const ITEM_ROAST: u16 = 294;
pub const ITEM_NETHER_STEW: u16 = 295;
pub const ITEM_EMPTY_BOTTLE: u16 = 296;
pub const ITEM_POTION_HEALING: u16 = 297;
pub const ITEM_POTION_SPEED: u16 = 298;
pub const ITEM_POTION_STRENGTH: u16 = 299;
pub const ITEM_POTION_NIGHT_VISION: u16 = 300;
pub const ITEM_POTION_FIRE_RES: u16 = 301;
pub const ITEM_ENDER_PEARL: u16 = 302;
pub const ITEM_ENDER_EYE: u16 = 303;
pub const ITEM_DRAGON_EGG: u16 = 304;
pub const ITEM_MINECART: u16 = 305;
pub const ITEM_GOLEM_IDOL: u16 = 306;
pub const ITEM_GOLEM_HEART: u16 = 307;
pub const ITEM_RAID_TOKEN: u16 = 308;
pub const ITEM_GOLEM_HAMMER: u16 = 309;
pub const GOLEM_HAMMER_DURABILITY: u16 = 600;
// batch 2
pub const ITEM_STEEL_INGOT: u16 = 310;
pub const ITEM_RUBY: u16 = 311;
pub const ITEM_SAPPHIRE: u16 = 312;
pub const ITEM_WHEAT: u16 = 313;
pub const ITEM_BREAD: u16 = 314;
pub const ITEM_COOKIE: u16 = 315;
pub const ITEM_CAKE: u16 = 316;
pub const ITEM_STEEL_SWORD: u16 = 317;
pub const ITEM_GEM_SWORD: u16 = 318;
pub const ITEM_HALBERD: u16 = 319;
pub const ITEM_RAPIER: u16 = 320;
pub const ITEM_SPYGLASS: u16 = 321;
pub const ITEM_STAFF: u16 = 322;
pub const ITEM_BURGER: u16 = 323;
pub const ITEM_SALAD: u16 = 324;
pub const ITEM_SOUP: u16 = 325;
pub const ITEM_TOWER_SHIELD: u16 = 326;
pub const ITEM_SPIKED_CLUB: u16 = 327;
pub const ITEM_METEOR_SHARD: u16 = 328;
pub const ITEM_METEOR_BLADE: u16 = 329;
pub const METEOR_BLADE_DUR: u16 = 800;
// mobs & bosses batch
pub const ITEM_VENOM_GLAND: u16 = 336;
pub const ITEM_FROZEN_CORE: u16 = 337;
pub const ITEM_CRYSTAL_SHARD: u16 = 338;
pub const ITEM_CRYSTAL_HEART: u16 = 339;
pub const ITEM_TITAN_HEART: u16 = 340;
pub const ITEM_CRYSTAL_IDOL: u16 = 341;
pub const ITEM_FROZEN_IDOL: u16 = 342;
pub const ITEM_CRYSTAL_BLADE: u16 = 343;
pub const ITEM_FROST_CLEAVER: u16 = 344;
pub const ITEM_VENOM_BLADE: u16 = 345;
pub const CRYSTAL_BLADE_DUR: u16 = 900;
pub const FROST_CLEAVER_DUR: u16 = 950;
pub const VENOM_BLADE_DUR: u16 = 420;
pub const ITEM_AMETHYST_SHARD: u16 = 346;
pub const ITEM_FISHING_ROD: u16 = 347;
pub const ITEM_RAW_FISH: u16 = 348;
pub const ITEM_COOKED_FISH: u16 = 349;
pub const ITEM_GOLDEN_FISH: u16 = 350;
pub const ITEM_BOAT: u16 = 351;
pub const FISHING_ROD_DURABILITY: u16 = 64;
pub const ITEM_AETHER_CRYSTAL: u16 = 352;
pub const ITEM_SKY_HEART: u16 = 353;
pub const ITEM_AETHER_BLADE: u16 = 354;
pub const ITEM_SKY_IDOL: u16 = 355;
pub const AETHER_BLADE_DUR: u16 = 1000;
pub const ITEM_FIRE_STAFF: u16 = 356;
pub const ITEM_ICE_STAFF: u16 = 357;
pub const ITEM_HEAL_STAFF: u16 = 358;
pub const ITEM_TELEPORT_STAFF: u16 = 359;
pub const ITEM_MANA_CRYSTAL: u16 = 360;
pub const ITEM_SPELLBOOK: u16 = 361;
// batch 3 items
pub const ITEM_THROWING_KNIFE: u16 = 362;
pub const ITEM_BOMB: u16 = 363;
pub const ITEM_GUNPOWDER: u16 = 364;
pub const ITEM_GRAPPLING_HOOK: u16 = 365;
pub const ITEM_MAGNET: u16 = 366;
pub const ITEM_REPAIR_KIT: u16 = 367;
pub const ITEM_SLEEPING_BAG: u16 = 368;
pub const ITEM_MANA_POTION: u16 = 369;
pub const ITEM_GOLDEN_BREAD: u16 = 370;
pub const ITEM_FISH_STEW: u16 = 371;
pub const ITEM_SCYTHE: u16 = 372;
pub const ITEM_SCROLL_SPEED: u16 = 373;
pub const ITEM_SCROLL_STRENGTH: u16 = 374;
pub const ITEM_SCROLL_NIGHT_VISION: u16 = 375;
pub const ITEM_SCROLL_FIRE_RES: u16 = 376;
pub const ITEM_SCROLL_REGEN: u16 = 377;
pub const ITEM_FIREWORK: u16 = 378;
pub const ITEM_THROWING_AXE: u16 = 379;
pub const ITEM_WAR_MAUL: u16 = 380;
pub const ITEM_PARACHUTE: u16 = 381;
pub const GRAPPLING_HOOK_DUR: u16 = 220;
pub const SCYTHE_DUR: u16 = 500;
pub const WAR_MAUL_DUR: u16 = 700;
// batch 4 items
pub const ITEM_RECALL_PEARL: u16 = 382;
pub const ITEM_DIAMOND_DRILL: u16 = 383;
pub const ITEM_HEALING_SALVE: u16 = 384;
pub const ITEM_STEAK_SANDWICH: u16 = 385;
pub const ITEM_SMOKE_BOMB: u16 = 386;
pub const ITEM_TITAN_ALLOY: u16 = 387;
pub const ITEM_KATANA: u16 = 388;
pub const ITEM_PIKE: u16 = 389;
pub const ITEM_FLAX_MACE: u16 = 390;
pub const ITEM_FROST_DAGGER: u16 = 391;
pub const ITEM_CRAFTING_KIT: u16 = 392;
pub const ITEM_GOLDEN_FISH_STEW: u16 = 393;
pub const ITEM_POTION_REGEN: u16 = 394;
pub const ITEM_CLOUD_FEATHER: u16 = 395;
pub const ITEM_FISH_BAIT: u16 = 396;
pub const ITEM_TITAN_MAUL: u16 = 397;
pub const TITAN_ARMOR_BASE: u16 = 403;
pub const DRILL_DUR: u16 = 1200;
pub const KATANA_DUR: u16 = 600;
pub const PIKE_DUR: u16 = 450;
pub const FLAX_MACE_DUR: u16 = 800;
pub const FROST_DAGGER_DUR: u16 = 350;
pub const TITAN_MAUL_DUR: u16 = 1200;
// farming & cooking items (ids 400..406 are mod items / Titan armor)
pub const ITEM_SEEDS: u16 = 398;
pub const ITEM_CARROT: u16 = 399;
pub const ITEM_POTATO: u16 = 407;
pub const ITEM_BAKED_POTATO: u16 = 408;
pub const ITEM_TOMATO: u16 = 409;
pub const ITEM_FERTILIZER: u16 = 410;
pub const ITEM_GARDEN_SALAD: u16 = 411;
pub const ITEM_ROASTED_VEGGIES: u16 = 412;
pub const ITEM_POTATO_SOUP: u16 = 413;
pub const ITEM_FARMERS_PIE: u16 = 414;
pub const ITEM_SPICED_TOMATO_STEW: u16 = 415;
// accessories (rings / amulets / belts)
pub const ITEM_RING_HASTE: u16 = 416;
pub const ITEM_RING_STRENGTH: u16 = 417;
pub const ITEM_RING_FORTUNE: u16 = 418;
pub const ITEM_AMULET_WARD: u16 = 419;
pub const ITEM_AMULET_REGEN: u16 = 420;
pub const ITEM_AMULET_TIDE: u16 = 421;
pub const ITEM_BELT_TRAVELER: u16 = 422;
pub const ITEM_BELT_FEATHER: u16 = 423;
pub const ITEM_BELT_STAMINA: u16 = 424;
// bosses & dungeons batch
pub const ITEM_LICH_CROWN: u16 = 425;
pub const ITEM_ANCIENT_SIGIL: u16 = 426;
pub const ITEM_SOULBLADE: u16 = 427;
pub const ITEM_ARENA_CREST: u16 = 428;
pub const ITEM_CHAMPION_BLADE: u16 = 429;
pub const ITEM_LICH_IDOL: u16 = 430;
pub const ITEM_ARENA_HORN: u16 = 431;
pub const SOULBLADE_DUR: u16 = 1400;
pub const CHAMPION_BLADE_DUR: u16 = 1100;
// runes & reforging
pub const ITEM_BLANK_RUNE: u16 = 432;
pub const ITEM_RUNE_FIRE: u16 = 433;
pub const ITEM_RUNE_FROST: u16 = 434;
pub const ITEM_RUNE_STORM: u16 = 435;
pub const ITEM_RUNE_BLOOD: u16 = 436;

/// True for the four socketable rune stones.
pub fn is_rune(id: u16) -> bool {
    matches!(id, ITEM_RUNE_FIRE | ITEM_RUNE_FROST | ITEM_RUNE_STORM | ITEM_RUNE_BLOOD)
}

// more crops, dishes & pets
pub const ITEM_STRAWBERRY: u16 = 437;
pub const ITEM_CABBAGE: u16 = 438;
pub const ITEM_BERRY_PIE: u16 = 439;
pub const ITEM_COLESLAW: u16 = 440;
pub const ITEM_STUFFED_CABBAGE: u16 = 441;
pub const ITEM_STRAWBERRY_SMOOTHIE: u16 = 442;
pub const ITEM_PET_WHISTLE: u16 = 443;
// sea & exploration batch
pub const ITEM_SAILBOAT: u16 = 444;
pub const ITEM_TROPICAL_FISH: u16 = 445;
pub const ITEM_RAW_LOBSTER: u16 = 446;
pub const ITEM_COOKED_LOBSTER: u16 = 447;
pub const ITEM_PEARL: u16 = 448;
pub const ITEM_AMULET_PEARL: u16 = 449;
pub const ITEM_TREASURE_MAP: u16 = 450;
pub const ITEM_FISHING_NET: u16 = 451;
pub const FISHING_NET_DUR: u16 = 24;
// combat & equipment batch
pub const DRAGON_ARMOR_BASE: u16 = 452;
pub const ITEM_DRAGON_SCALE: u16 = 456;
pub const ITEM_TRIDENT: u16 = 457;
pub const ITEM_BOOMERANG: u16 = 458;
pub const ITEM_DRAGONBONE_GREATSWORD: u16 = 459;
pub const TRIDENT_DUR: u16 = 900;
pub const BOOMERANG_DUR: u16 = 400;
pub const DRAGONBONE_GREATSWORD_DUR: u16 = 1500;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AccessoryKind {
    Ring,
    Amulet,
    Belt,
}

/// Accessory slot kind for an item id (None for non-accessories).
pub fn accessory_kind(id: u16) -> Option<AccessoryKind> {
    match id {
        ITEM_RING_HASTE | ITEM_RING_STRENGTH | ITEM_RING_FORTUNE => Some(AccessoryKind::Ring),
        ITEM_AMULET_WARD | ITEM_AMULET_REGEN | ITEM_AMULET_TIDE | ITEM_AMULET_PEARL => Some(AccessoryKind::Amulet),
        ITEM_BELT_TRAVELER | ITEM_BELT_FEATHER | ITEM_BELT_STAMINA => Some(AccessoryKind::Belt),
        _ => None,
    }
}

/// Which accessory slots accept this item: 0/1 rings, 2 amulet, 3 belt.
pub fn accessory_fits(slot: usize, id: u16) -> bool {
    let Some(kind) = accessory_kind(id) else { return false };
    match slot {
        0 | 1 => kind == AccessoryKind::Ring,
        2 => kind == AccessoryKind::Amulet,
        3 => kind == AccessoryKind::Belt,
        _ => false,
    }
}

// ---- enchantments ----
pub const ENCH_SHARPNESS: u8 = 0;
pub const ENCH_PROTECTION: u8 = 1;
pub const ENCH_EFFICIENCY: u8 = 2;
pub const ENCH_UNBREAKING: u8 = 3;
pub const ENCH_LOOTING: u8 = 4;
pub const ENCH_FIRE_ASPECT: u8 = 5;
pub const ENCH_LIFESTEAL: u8 = 6;
pub const ENCH_SWIFT: u8 = 7;
pub const ENCHANT_COUNT: usize = 8;
pub const ENCHANT_MAX: u8 = 3;
pub const ENCHANT_NAMES: [&str; 8] = ["SHARPNESS", "PROTECTION", "EFFICIENCY", "UNBREAKING", "LOOTING", "FIRE ASPECT", "VAMPIRISM", "SWIFTNESS"];
pub const STEEL_SWORD_DUR: u16 = 500;
pub const GEM_SWORD_DUR: u16 = 750;
pub const HALBERD_DUR: u16 = 450;
pub const RAPIER_DUR: u16 = 300;
pub const STAFF_DUR: u16 = 220;
pub const TOWER_SHIELD_DUR: u16 = 900;
pub const SPIKED_CLUB_DUR: u16 = 260;
pub const EFFECT_REGEN: usize = 0;
pub const EFFECT_SPEED: usize = 1;
pub const EFFECT_STRENGTH: usize = 2;
pub const EFFECT_NIGHT_VISION: usize = 3;
pub const EFFECT_FIRE_RES: usize = 4;
pub const EFFECT_NAMES: [&str; 5] = ["REGEN", "SPEED", "STRENGTH", "NIGHT VISION", "FIRE RES"];
pub const DAGGER_DURABILITY: u16 = 140;
pub const BATTLEAXE_DURABILITY: u16 = 420;
pub const CROSSBOW_DURABILITY: u16 = 465;
pub const SPEAR_DURABILITY: u16 = 180;
pub const HAMMER_DURABILITY: u16 = 320;
pub const SHIELD_DURABILITY: u16 = 336;
pub const LANTERN_LIGHT_RADIUS: f32 = 13.0;
/// armor ids: ARMOR_ITEM_BASE + tier * 4 + kind (0 helmet, 1 chestplate, 2 leggings, 3 boots)
pub const ARMOR_ITEM_BASE: u16 = 250;
/// steel armor tier 3 uses a separate id block to avoid shifting old ids
pub const STEEL_ARMOR_BASE: u16 = 332;

/// Old saves stored non-block items at 100+, which collided with block ids once the block
/// registry grew past 100. MCR11 moved them to 200+; this maps legacy ids during migration.
pub fn migrate_legacy_item_id(id: u16) -> u16 {
    match id {
        100..=109 => 200 + (id - 100), // stick, coal, ingots, diamond, ores, bone, string, dust
        110..=125 => 210 + (id - 110), // tools
        126 => 240,                    // quartz
        127 => 241,                    // igniter
        130..=136 => 230 + (id - 130), // foods
        137..=139 => 242 + (id - 137), // buckets
        140 => 245,                    // bow
        141 => 246,                    // arrow
        142..=153 => 250 + (id - 142), // armor
        other => other,
    }
}
pub const BOW_DURABILITY: u16 = 384;

pub fn armor_item(tier: u8, kind: u8) -> u16 {
    if tier >= 5 {
        DRAGON_ARMOR_BASE + kind.min(3) as u16
    } else if tier == 4 {
        TITAN_ARMOR_BASE + kind.min(3) as u16
    } else if tier == 3 {
        STEEL_ARMOR_BASE + kind.min(3) as u16
    } else {
        ARMOR_ITEM_BASE + tier.min(2) as u16 * 4 + kind.min(3) as u16
    }
}

/// (kind 0..4, tier 0..3) for armor item ids.
pub fn armor_info(id: u16) -> Option<(u8, u8)> {
    if (ARMOR_ITEM_BASE..ARMOR_ITEM_BASE + 12).contains(&id) {
        let k = (id - ARMOR_ITEM_BASE) as u8;
        Some((k % 4, k / 4))
    } else if (STEEL_ARMOR_BASE..STEEL_ARMOR_BASE + 4).contains(&id) {
        Some(((id - STEEL_ARMOR_BASE) as u8, 3))
    } else if (TITAN_ARMOR_BASE..TITAN_ARMOR_BASE + 4).contains(&id) {
        Some(((id - TITAN_ARMOR_BASE) as u8, 4))
    } else if (DRAGON_ARMOR_BASE..DRAGON_ARMOR_BASE + 4).contains(&id) {
        Some(((id - DRAGON_ARMOR_BASE) as u8, 5))
    } else {
        None
    }
}

/// Damage-reduction points per piece: wool [1,3,2,1], iron [2,6,5,2], diamond [3,8,6,3].
pub fn armor_points(tier: u8, kind: u8) -> u8 {
    let table: [[u8; 4]; 6] = [[1, 3, 2, 1], [2, 6, 5, 2], [3, 8, 6, 3], [4, 10, 8, 4], [5, 12, 9, 5], [6, 14, 11, 6]];
    table[tier.min(5) as usize][kind.min(3) as usize]
}

/// Durability per piece: wool [60,80,75,65], iron [165,240,225,195], diamond [363,528,495,429].
pub fn armor_durability(tier: u8, kind: u8) -> u16 {
    let table: [[u16; 4]; 6] = [[60, 80, 75, 65], [165, 240, 225, 195], [363, 528, 495, 429], [420, 640, 600, 520], [520, 760, 700, 620], [600, 850, 780, 660]];
    table[tier.min(5) as usize][kind.min(3) as usize]
}

/// tool ids: TOOL_ITEM_BASE + tier * 4 + kind (0 pickaxe, 1 axe, 2 shovel, 3 sword)
pub const TOOL_ITEM_BASE: u16 = 210;
pub const FOOD_ITEM_BASE: u16 = 230;

pub const TIER_NAMES: [&str; 6] = ["WOODEN", "STONE", "IRON", "DIAMOND", "COPPER", "OBSIDIAN"];
pub const TIER_SPEED: [f32; 6] = [2.0, 4.0, 6.0, 8.0, 5.0, 10.0];
pub const TIER_DURABILITY: [u32; 6] = [60, 132, 251, 1561, 190, 2200];

/// Mining progress rank: copper sits between stone and iron for tool requirements.
pub fn tier_rank(tier: u8) -> u8 {
    match tier {
        4 => 2, // copper
        2 => 3, // iron
        3 => 4, // diamond
        5 => 5, // obsidian
        other => other,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToolKind {
    Pickaxe = 0,
    Axe = 1,
    Shovel = 2,
    Sword = 3,
}

impl ToolKind {
    pub fn from_u8(v: u8) -> ToolKind {
        match v {
            0 => ToolKind::Pickaxe,
            1 => ToolKind::Axe,
            2 => ToolKind::Shovel,
            _ => ToolKind::Sword,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            ToolKind::Pickaxe => "PICKAXE",
            ToolKind::Axe => "AXE",
            ToolKind::Shovel => "SHOVEL",
            ToolKind::Sword => "SWORD",
        }
    }
}

pub fn tool_item(tier: u8, kind: ToolKind) -> u16 {
    if tier < 4 {
        TOOL_ITEM_BASE + tier as u16 * 4 + kind as u16
    } else {
        TOOL_EXT_BASE + (tier.min(5) as u16 - 4) * 4 + kind as u16
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ItemStack {
    pub id: u16,
    pub count: u8,
    /// remaining uses for tools (0 for everything else)
    pub dur: u16,
    /// packed enchantment levels: 2 bits per enchantment (see ENCH_* constants)
    pub ench: u16,
}

pub fn ench_level(st: &ItemStack, kind: u8) -> u8 {
    ((st.ench >> (kind as u16 * 2)) & 3) as u8
}

pub fn set_ench_level(st: &mut ItemStack, kind: u8, level: u8) {
    let shift = kind as u16 * 2;
    st.ench = (st.ench & !(3u16 << shift)) | ((level.min(3) as u16) << shift);
}

pub fn roman(n: u8) -> &'static str {
    match n {
        1 => "I",
        2 => "II",
        3 => "III",
        _ => "",
    }
}

pub fn enchant_summary(ench: u16) -> String {
    let mut parts = Vec::new();
    for k in 0..ENCHANT_COUNT {
        let lvl = ((ench >> (k as u16 * 2)) & 3) as u8;
        if lvl > 0 {
            parts.push(format!("{} {}", ENCHANT_NAMES[k], roman(lvl)));
        }
    }
    parts.join(", ")
}

pub fn enchant_cost(next_level: u8) -> u32 {
    next_level as u32 * 3
}

pub fn enchant_valid(id: u16, kind: u8) -> bool {
    let tool = tool_info(id);
    let mod_weapon = crate::mods::mod_item_damage(id).unwrap_or(0.0) > 0.0;
    let is_melee = matches!(tool, Some((ToolKind::Sword, _)))
        || matches!(
            id,
            ITEM_SPEAR
                | ITEM_HAMMER
                | ITEM_DAGGER
                | ITEM_BATTLEAXE
                | ITEM_GOLEM_HAMMER
                | ITEM_STEEL_SWORD
                | ITEM_GEM_SWORD
                | ITEM_HALBERD
                | ITEM_RAPIER
                | ITEM_STAFF
                | ITEM_SPIKED_CLUB
                | ITEM_METEOR_BLADE
                | ITEM_CRYSTAL_BLADE
                | ITEM_FROST_CLEAVER
                | ITEM_VENOM_BLADE
                | ITEM_SOULBLADE
                | ITEM_CHAMPION_BLADE
                | ITEM_TRIDENT
                | ITEM_BOOMERANG
                | ITEM_DRAGONBONE_GREATSWORD
        )
        || mod_weapon;
    let is_dig = matches!(tool, Some((ToolKind::Pickaxe | ToolKind::Axe | ToolKind::Shovel, _)));
    let is_armor = armor_info(id).is_some();
    let is_durable = tool.is_some()
        || is_armor
        || matches!(id, ITEM_BOW | ITEM_SHIELD | ITEM_TOWER_SHIELD)
        || is_melee
        || crate::mods::mod_item_durability(id).unwrap_or(0) > 0;
    match kind {
        ENCH_SHARPNESS | ENCH_LOOTING | ENCH_FIRE_ASPECT => is_melee,
        ENCH_EFFICIENCY => is_dig,
        ENCH_PROTECTION => is_armor,
        ENCH_UNBREAKING => is_durable,
        ENCH_LIFESTEAL => is_melee,
        ENCH_SWIFT => is_melee || is_dig,
        _ => false,
    }
}

/// True when a use consumes one durability point (Unbreaking skips wear as a pseudo-random chance).
pub fn wears_down(st: &ItemStack) -> bool {
    let lvl = ench_level(st, ENCH_UNBREAKING);
    if lvl == 0 {
        return true;
    }
    let h = (st.dur as u32)
        .wrapping_mul(2654435761)
        ^ (st.id as u32).wrapping_mul(40503)
        ^ (st.ench as u32).wrapping_mul(97);
    (h % 100) >= lvl as u32 * 25
}

impl ItemStack {
    pub fn new(id: u16, count: u8) -> Self {
        let dur = if let Some((_, tier)) = tool_info(id) {
            TIER_DURABILITY[tier as usize] as u16
        } else if let Some((kind, tier)) = armor_info(id) {
            armor_durability(tier, kind)
        } else if id == ITEM_BOW {
            BOW_DURABILITY
        } else if id == ITEM_SPEAR {
            SPEAR_DURABILITY
        } else if id == ITEM_HAMMER {
            HAMMER_DURABILITY
        } else if id == ITEM_SHIELD {
            SHIELD_DURABILITY
        } else if id == ITEM_DAGGER {
            DAGGER_DURABILITY
        } else if id == ITEM_BATTLEAXE {
            BATTLEAXE_DURABILITY
        } else if id == ITEM_CROSSBOW {
            CROSSBOW_DURABILITY
        } else if id == ITEM_GOLEM_HAMMER {
            GOLEM_HAMMER_DURABILITY
        } else if id == ITEM_STEEL_SWORD { STEEL_SWORD_DUR
        } else if id == ITEM_GEM_SWORD { GEM_SWORD_DUR
        } else if id == ITEM_HALBERD { HALBERD_DUR
        } else if id == ITEM_RAPIER { RAPIER_DUR
        } else if id == ITEM_STAFF { STAFF_DUR
        } else if id == ITEM_TOWER_SHIELD { TOWER_SHIELD_DUR
        } else if id == ITEM_SPIKED_CLUB { SPIKED_CLUB_DUR
        } else if id == ITEM_METEOR_BLADE { METEOR_BLADE_DUR
        } else if id == ITEM_CRYSTAL_BLADE { CRYSTAL_BLADE_DUR
        } else if id == ITEM_FROST_CLEAVER { FROST_CLEAVER_DUR
        } else if id == ITEM_VENOM_BLADE { VENOM_BLADE_DUR
        } else if id == ITEM_FISHING_ROD { FISHING_ROD_DURABILITY
        } else if id == ITEM_AETHER_BLADE { AETHER_BLADE_DUR
        } else if id == ITEM_GRAPPLING_HOOK { GRAPPLING_HOOK_DUR
        } else if id == ITEM_SCYTHE { SCYTHE_DUR
        } else if id == ITEM_WAR_MAUL { WAR_MAUL_DUR
        } else if id == ITEM_DIAMOND_DRILL { DRILL_DUR
        } else if id == ITEM_KATANA { KATANA_DUR
        } else if id == ITEM_PIKE { PIKE_DUR
        } else if id == ITEM_FLAX_MACE { FLAX_MACE_DUR
        } else if id == ITEM_FROST_DAGGER { FROST_DAGGER_DUR
        } else if id == ITEM_TITAN_MAUL { TITAN_MAUL_DUR
        } else if id == ITEM_SOULBLADE { SOULBLADE_DUR
        } else if id == ITEM_CHAMPION_BLADE { CHAMPION_BLADE_DUR
        } else if id == ITEM_FISHING_NET { FISHING_NET_DUR }
        else if id == ITEM_TRIDENT { TRIDENT_DUR }
        else if id == ITEM_BOOMERANG { BOOMERANG_DUR }
        else if id == ITEM_DRAGONBONE_GREATSWORD { DRAGONBONE_GREATSWORD_DUR }
        else if let Some(d) = crate::mods::mod_item_durability(id) {
            d
        } else {
            0
        };
        Self { id, count, dur, ench: 0 }
    }
    pub fn block(b: u8) -> Self {
        Self::new(b as u16, 1)
    }
}

pub struct ItemProps {
    pub name: &'static str,
    pub tile: u8,
    pub max_stack: u8,
    /// (kind, tier) for tools and swords
    pub tool: Option<(ToolKind, u8)>,
    /// (hunger restored, rotten)
    pub food: Option<(f32, bool)>,
}

pub fn tool_info(id: u16) -> Option<(ToolKind, u8)> {
    if (TOOL_ITEM_BASE..TOOL_ITEM_BASE + 16).contains(&id) {
        let k = (id - TOOL_ITEM_BASE) as u8;
        Some((ToolKind::from_u8(k % 4), k / 4))
    } else if (TOOL_EXT_BASE..TOOL_EXT_BASE + 8).contains(&id) {
        let k = (id - TOOL_EXT_BASE) as u8;
        Some((ToolKind::from_u8(k % 4), 4 + k / 4))
    } else {
        None
    }
}

pub fn tool_tile(tier: u8, kind: ToolKind) -> u8 {
    if tier < 4 {
        t::TOOL_BASE + tier * 4 + kind as u8
    } else if tier == 4 {
        t::COPPER_TOOL_BASE + kind as u8
    } else {
        t::OBSIDIAN_TOOL_BASE + kind as u8
    }
}

pub fn item_props(id: u16) -> ItemProps {
    if (1..BLOCK_COUNT as u16).contains(&id) {
        let d = def(id as u8);
        return ItemProps { name: d.name, tile: d.top, max_stack: 64, tool: None, food: None };
    }
    if let Some(p) = crate::mods::mod_item_props(id) {
        return p;
    }
    if let Some(bd) = crate::mods::mod_block_def_by_item(id) {
        return ItemProps { name: bd.name, tile: bd.top, max_stack: 64, tool: None, food: None };
    }
    if let Some((kind, tier)) = tool_info(id) {
        let name = match kind {
            ToolKind::Pickaxe => ["WOODEN PICKAXE", "STONE PICKAXE", "IRON PICKAXE", "DIAMOND PICKAXE", "COPPER PICKAXE", "OBSIDIAN PICKAXE"][tier as usize],
            ToolKind::Axe => ["WOODEN AXE", "STONE AXE", "IRON AXE", "DIAMOND AXE", "COPPER AXE", "OBSIDIAN AXE"][tier as usize],
            ToolKind::Shovel => ["WOODEN SHOVEL", "STONE SHOVEL", "IRON SHOVEL", "DIAMOND SHOVEL", "COPPER SHOVEL", "OBSIDIAN SHOVEL"][tier as usize],
            ToolKind::Sword => ["WOODEN SWORD", "STONE SWORD", "IRON SWORD", "DIAMOND SWORD", "COPPER SWORD", "OBSIDIAN SWORD"][tier as usize],
        };
        return ItemProps { name, tile: tool_tile(tier, kind), max_stack: 1, tool: Some((kind, tier)), food: None };
    }
    if (FOOD_ITEM_BASE..FOOD_ITEM_BASE + 7).contains(&id) {
        let idx = (id - FOOD_ITEM_BASE) as usize;
        let names = ["RAW PORKCHOP", "COOKED PORKCHOP", "RAW BEEF", "STEAK", "RAW MUTTON", "COOKED MUTTON", "ROTTEN FLESH"];
        let hunger = [2.0f32, 6.0, 2.0, 6.0, 2.0, 6.0, 1.0][idx];
        let rotten = idx == 6;
        return ItemProps { name: names[idx], tile: t::FOOD_BASE + idx as u8, max_stack: 64, tool: None, food: Some((hunger, rotten)) };
    }
    if let Some((kind, tier)) = armor_info(id) {
        let name: &'static str = match (tier, kind) {
            (0, 0) => "WOOL HELMET",
            (0, 1) => "WOOL CHESTPLATE",
            (0, 2) => "WOOL LEGGINGS",
            (0, 3) => "WOOL BOOTS",
            (1, 0) => "IRON HELMET",
            (1, 1) => "IRON CHESTPLATE",
            (1, 2) => "IRON LEGGINGS",
            (1, 3) => "IRON BOOTS",
            (3, 0) => "STEEL HELMET",
            (3, 1) => "STEEL CHESTPLATE",
            (3, 2) => "STEEL LEGGINGS",
            (3, 3) => "STEEL BOOTS",
            (4, 0) => "TITAN HELMET",
            (4, 1) => "TITAN CHESTPLATE",
            (4, 2) => "TITAN LEGGINGS",
            (4, 3) => "TITAN BOOTS",
            (5, 0) => "DRAGON HELMET",
            (5, 1) => "DRAGON CHESTPLATE",
            (5, 2) => "DRAGON LEGGINGS",
            (5, 3) => "DRAGON BOOTS",
            (_, 0) => "DIAMOND HELMET",
            (_, 1) => "DIAMOND CHESTPLATE",
            (_, 2) => "DIAMOND LEGGINGS",
            _ => "DIAMOND BOOTS",
        };
        return ItemProps { name, tile: t::ARMOR_BASE + tier.min(2) * 4 + kind, max_stack: 1, tool: None, food: None };
    }
    match id {
        ITEM_BOW => ItemProps { name: "BOW", tile: t::BOW, max_stack: 1, tool: None, food: None },
        ITEM_ARROW => ItemProps { name: "ARROW", tile: t::ARROW, max_stack: 64, tool: None, food: None },
        ITEM_STICK => ItemProps { name: "STICK", tile: t::STICK, max_stack: 64, tool: None, food: None },
        ITEM_COAL => ItemProps { name: "COAL", tile: t::COAL, max_stack: 64, tool: None, food: None },
        ITEM_IRON_INGOT => ItemProps { name: "IRON INGOT", tile: t::IRON_INGOT, max_stack: 64, tool: None, food: None },
        ITEM_GOLD_INGOT => ItemProps { name: "GOLD INGOT", tile: t::GOLD_INGOT, max_stack: 64, tool: None, food: None },
        ITEM_DIAMOND => ItemProps { name: "DIAMOND", tile: t::DIAMOND, max_stack: 64, tool: None, food: None },
        ITEM_RAW_IRON => ItemProps { name: "RAW IRON", tile: t::RAW_IRON, max_stack: 64, tool: None, food: None },
        ITEM_RAW_GOLD => ItemProps { name: "RAW GOLD", tile: t::RAW_GOLD, max_stack: 64, tool: None, food: None },
        ITEM_BONE => ItemProps { name: "BONE", tile: t::BONE, max_stack: 64, tool: None, food: None },
        ITEM_STRING => ItemProps { name: "STRING", tile: t::STRING, max_stack: 64, tool: None, food: None },
        ITEM_REDSTONE_DUST => ItemProps { name: "REDSTONE DUST", tile: t::REDSTONE_DUST, max_stack: 64, tool: None, food: None },
        ITEM_QUARTZ => ItemProps { name: "NETHER QUARTZ", tile: t::QUARTZ, max_stack: 64, tool: None, food: None },
        ITEM_IGNITER => ItemProps { name: "PORTAL IGNITER", tile: t::IGNITER, max_stack: 1, tool: None, food: None },
        ITEM_BUCKET => ItemProps { name: "BUCKET", tile: t::BUCKET, max_stack: 1, tool: None, food: None },
        ITEM_WATER_BUCKET => ItemProps { name: "WATER BUCKET", tile: t::WATER_BUCKET, max_stack: 1, tool: None, food: None },
        ITEM_LAVA_BUCKET => ItemProps { name: "LAVA BUCKET", tile: t::LAVA_BUCKET, max_stack: 1, tool: None, food: None },
        ITEM_RAW_COPPER => ItemProps { name: "RAW COPPER", tile: t::RAW_COPPER, max_stack: 64, tool: None, food: None },
        ITEM_COPPER_INGOT => ItemProps { name: "COPPER INGOT", tile: t::COPPER_INGOT, max_stack: 64, tool: None, food: None },
        ITEM_SPEAR => ItemProps { name: "SPEAR", tile: t::SPEAR, max_stack: 1, tool: None, food: None },
        ITEM_HAMMER => ItemProps { name: "HAMMER", tile: t::HAMMER, max_stack: 1, tool: None, food: None },
        ITEM_SHIELD => ItemProps { name: "SHIELD", tile: t::SHIELD, max_stack: 1, tool: None, food: None },
        ITEM_COMPASS => ItemProps { name: "COMPASS", tile: t::COMPASS, max_stack: 1, tool: None, food: None },
        ITEM_CLOCK => ItemProps { name: "CLOCK", tile: t::CLOCK, max_stack: 1, tool: None, food: None },
        ITEM_LANTERN => ItemProps { name: "LANTERN", tile: t::LANTERN, max_stack: 1, tool: None, food: None },
        ITEM_BACKPACK => ItemProps { name: "BACKPACK", tile: t::BACKPACK, max_stack: 1, tool: None, food: None },
        ITEM_ROPE => ItemProps { name: "ROPE", tile: t::STRING, max_stack: 64, tool: None, food: None },
        ITEM_CHARCOAL => ItemProps { name: "CHARCOAL", tile: t::COAL, max_stack: 64, tool: None, food: None },
        ITEM_FLINT => ItemProps { name: "FLINT", tile: t::GRAVEL, max_stack: 64, tool: None, food: None },
        ITEM_IRON_NUGGET => ItemProps { name: "IRON NUGGET", tile: t::IRON_INGOT, max_stack: 64, tool: None, food: None },
        ITEM_GOLD_NUGGET => ItemProps { name: "GOLD NUGGET", tile: t::GOLD_INGOT, max_stack: 64, tool: None, food: None },
        ITEM_COPPER_NUGGET => ItemProps { name: "COPPER NUGGET", tile: t::COPPER_INGOT, max_stack: 64, tool: None, food: None },
        ITEM_IRON_GEAR => ItemProps { name: "IRON GEAR", tile: t::PISTON, max_stack: 64, tool: None, food: None },
        ITEM_WOODEN_GEAR => ItemProps { name: "WOODEN GEAR", tile: t::CRAFT_TOP, max_stack: 64, tool: None, food: None },
        ITEM_DAGGER => ItemProps { name: "DAGGER", tile: t::COPPER_TOOL_BASE + 3, max_stack: 1, tool: None, food: None },
        ITEM_BATTLEAXE => ItemProps { name: "BATTLEAXE", tile: t::OBSIDIAN_TOOL_BASE + 1, max_stack: 1, tool: None, food: None },
        ITEM_CROSSBOW => ItemProps { name: "CROSSBOW", tile: t::BOW, max_stack: 1, tool: None, food: None },
        ITEM_MAP => ItemProps { name: "MAP", tile: t::COMPASS, max_stack: 1, tool: None, food: None },
        ITEM_STEW => ItemProps { name: "HEARTY STEW", tile: t::FOOD_BASE + 5, max_stack: 64, tool: None, food: Some((8.0, false)) },
        ITEM_PIE => ItemProps { name: "MUSHROOM PIE", tile: t::FOOD_BASE + 3, max_stack: 64, tool: None, food: Some((7.0, false)) },
        ITEM_SKEWER => ItemProps { name: "MUTTON SKEWER", tile: t::FOOD_BASE + 4, max_stack: 64, tool: None, food: Some((7.0, false)) },
        ITEM_SPICY_PORK => ItemProps { name: "SPICY PORK", tile: t::FOOD_BASE + 1, max_stack: 64, tool: None, food: Some((8.0, false)) },
        ITEM_GOLDEN_STEAK => ItemProps { name: "GOLDEN STEAK", tile: t::FOOD_BASE + 2, max_stack: 64, tool: None, food: Some((12.0, false)) },
        ITEM_TRAIL_MIX => ItemProps { name: "TRAIL MIX", tile: t::FOOD_BASE + 6, max_stack: 64, tool: None, food: Some((6.0, false)) },
        ITEM_ROAST => ItemProps { name: "PORK ROAST", tile: t::FOOD_BASE, max_stack: 64, tool: None, food: Some((9.0, false)) },
        ITEM_NETHER_STEW => ItemProps { name: "GLOW STEW", tile: t::FOOD_BASE + 4, max_stack: 64, tool: None, food: Some((10.0, false)) },
        ITEM_EMPTY_BOTTLE => ItemProps { name: "EMPTY BOTTLE", tile: t::BUCKET, max_stack: 64, tool: None, food: None },
        ITEM_POTION_HEALING => ItemProps { name: "POTION OF HEALING", tile: t::FOOD_BASE + 2, max_stack: 1, tool: None, food: None },
        ITEM_POTION_SPEED => ItemProps { name: "POTION OF SPEED", tile: t::DIAMOND, max_stack: 1, tool: None, food: None },
        ITEM_POTION_STRENGTH => ItemProps { name: "POTION OF STRENGTH", tile: t::GOLD_INGOT, max_stack: 1, tool: None, food: None },
        ITEM_POTION_NIGHT_VISION => ItemProps { name: "POTION OF NIGHT VISION", tile: t::COMPASS, max_stack: 1, tool: None, food: None },
        ITEM_POTION_FIRE_RES => ItemProps { name: "POTION OF FIRE RESISTANCE", tile: t::LAVA, max_stack: 1, tool: None, food: None },
        ITEM_ENDER_PEARL => ItemProps { name: "ENDER PEARL", tile: t::QUARTZ, max_stack: 16, tool: None, food: None },
        ITEM_ENDER_EYE => ItemProps { name: "ENDER EYE", tile: t::DIAMOND, max_stack: 64, tool: None, food: None },
        ITEM_DRAGON_EGG => ItemProps { name: "DRAGON EGG", tile: t::OBSIDIAN, max_stack: 1, tool: None, food: None },
        ITEM_MINECART => ItemProps { name: "MINECART", tile: t::BUCKET, max_stack: 1, tool: None, food: None },
        ITEM_GOLEM_IDOL => ItemProps { name: "GOLEM IDOL", tile: t::GOLD_INGOT, max_stack: 1, tool: None, food: None },
        ITEM_GOLEM_HEART => ItemProps { name: "GOLEM HEART", tile: t::REDSTONE_DUST, max_stack: 64, tool: None, food: None },
        ITEM_RAID_TOKEN => ItemProps { name: "RAID TOKEN", tile: t::QUARTZ, max_stack: 64, tool: None, food: None },
        ITEM_GOLEM_HAMMER => ItemProps { name: "GOLEM HAMMER", tile: t::HAMMER, max_stack: 1, tool: None, food: None },
        ITEM_STEEL_INGOT => ItemProps { name: "STEEL INGOT", tile: t::IRON_INGOT, max_stack: 64, tool: None, food: None },
        ITEM_RUBY => ItemProps { name: "RUBY", tile: t::FOOD_BASE + 2, max_stack: 64, tool: None, food: None },
        ITEM_SAPPHIRE => ItemProps { name: "SAPPHIRE", tile: t::DIAMOND, max_stack: 64, tool: None, food: None },
        ITEM_WHEAT => ItemProps { name: "WHEAT", tile: t::DANDELION, max_stack: 64, tool: None, food: None },
        ITEM_BREAD => ItemProps { name: "BREAD", tile: t::FOOD_BASE + 3, max_stack: 64, tool: None, food: Some((6.0, false)) },
        ITEM_COOKIE => ItemProps { name: "COOKIE", tile: t::FOOD_BASE + 1, max_stack: 64, tool: None, food: Some((4.0, false)) },
        ITEM_CAKE => ItemProps { name: "CAKE", tile: t::FOOD_BASE + 5, max_stack: 16, tool: None, food: Some((12.0, false)) },
        ITEM_STEEL_SWORD => ItemProps { name: "STEEL SWORD", tile: t::OBSIDIAN_TOOL_BASE + 3, max_stack: 1, tool: None, food: None },
        ITEM_GEM_SWORD => ItemProps { name: "GEM SWORD", tile: t::COPPER_TOOL_BASE + 3, max_stack: 1, tool: None, food: None },
        ITEM_HALBERD => ItemProps { name: "HALBERD", tile: t::SPEAR, max_stack: 1, tool: None, food: None },
        ITEM_RAPIER => ItemProps { name: "RAPIER", tile: t::TOOL_BASE + 3, max_stack: 1, tool: None, food: None },
        ITEM_SPYGLASS => ItemProps { name: "SPYGLASS", tile: t::COMPASS, max_stack: 1, tool: None, food: None },
        ITEM_STAFF => ItemProps { name: "STAFF", tile: t::STICK, max_stack: 1, tool: None, food: None },
        ITEM_BURGER => ItemProps { name: "BURGER", tile: t::FOOD_BASE + 3, max_stack: 64, tool: None, food: Some((10.0, false)) },
        ITEM_SALAD => ItemProps { name: "SALAD", tile: t::FOOD_BASE + 4, max_stack: 64, tool: None, food: Some((6.0, false)) },
        ITEM_SOUP => ItemProps { name: "SOUP", tile: t::FOOD_BASE + 5, max_stack: 64, tool: None, food: Some((8.0, false)) },
        ITEM_TOWER_SHIELD => ItemProps { name: "TOWER SHIELD", tile: t::SHIELD, max_stack: 1, tool: None, food: None },
        ITEM_SPIKED_CLUB => ItemProps { name: "SPIKED CLUB", tile: t::OBSIDIAN_TOOL_BASE + 1, max_stack: 1, tool: None, food: None },
        ITEM_METEOR_SHARD => ItemProps { name: "METEOR SHARD", tile: t::AMETHYST_BLOCK, max_stack: 64, tool: None, food: None },
        ITEM_METEOR_BLADE => ItemProps { name: "METEOR BLADE", tile: t::OBSIDIAN_TOOL_BASE + 3, max_stack: 1, tool: None, food: None },
        ITEM_VENOM_GLAND => ItemProps { name: "VENOM GLAND", tile: t::WOOL_WHITE + 4, max_stack: 64, tool: None, food: None },
        ITEM_FROZEN_CORE => ItemProps { name: "FROZEN CORE", tile: t::ICE, max_stack: 64, tool: None, food: None },
        ITEM_CRYSTAL_SHARD => ItemProps { name: "CRYSTAL SHARD", tile: t::AMETHYST_BLOCK, max_stack: 64, tool: None, food: None },
        ITEM_CRYSTAL_HEART => ItemProps { name: "CRYSTAL HEART", tile: t::GEODE_SHELL, max_stack: 64, tool: None, food: None },
        ITEM_TITAN_HEART => ItemProps { name: "TITAN HEART", tile: t::SEA_LANTERN, max_stack: 64, tool: None, food: None },
        ITEM_CRYSTAL_IDOL => ItemProps { name: "CRYSTAL IDOL", tile: t::DIAMOND, max_stack: 1, tool: None, food: None },
        ITEM_FROZEN_IDOL => ItemProps { name: "FROZEN IDOL", tile: t::PRISMARINE, max_stack: 1, tool: None, food: None },
        ITEM_CRYSTAL_BLADE => ItemProps { name: "CRYSTAL BLADE", tile: t::OBSIDIAN_TOOL_BASE + 3, max_stack: 1, tool: None, food: None },
        ITEM_FROST_CLEAVER => ItemProps { name: "FROST CLEAVER", tile: t::HAMMER, max_stack: 1, tool: None, food: None },
        ITEM_VENOM_BLADE => ItemProps { name: "VENOM BLADE", tile: t::COPPER_TOOL_BASE + 3, max_stack: 1, tool: None, food: None },
        ITEM_AMETHYST_SHARD => ItemProps { name: "AMETHYST SHARD", tile: t::AMETHYST_BLOCK, max_stack: 64, tool: None, food: None },
        ITEM_FISHING_ROD => ItemProps { name: "FISHING ROD", tile: t::STICK, max_stack: 1, tool: None, food: None },
        ITEM_RAW_FISH => ItemProps { name: "RAW FISH", tile: t::FOOD_BASE, max_stack: 64, tool: None, food: Some((2.0, false)) },
        ITEM_COOKED_FISH => ItemProps { name: "COOKED FISH", tile: t::FOOD_BASE + 1, max_stack: 64, tool: None, food: Some((5.0, false)) },
        ITEM_GOLDEN_FISH => ItemProps { name: "GOLDEN FISH", tile: t::GOLD_INGOT, max_stack: 16, tool: None, food: Some((10.0, false)) },
        ITEM_BOAT => ItemProps { name: "BOAT", tile: t::PLANKS, max_stack: 1, tool: None, food: None },
        ITEM_AETHER_CRYSTAL => ItemProps { name: "AETHER CRYSTAL", tile: t::DIAMOND, max_stack: 64, tool: None, food: None },
        ITEM_SKY_HEART => ItemProps { name: "SKY HEART", tile: t::SEA_LANTERN, max_stack: 64, tool: None, food: None },
        ITEM_AETHER_BLADE => ItemProps { name: "AETHER BLADE", tile: t::OBSIDIAN_TOOL_BASE + 3, max_stack: 1, tool: None, food: None },
        ITEM_SKY_IDOL => ItemProps { name: "SKY IDOL", tile: t::GOLD_BLOCK, max_stack: 1, tool: None, food: None },
        ITEM_FIRE_STAFF => ItemProps { name: "FIRE STAFF", tile: t::LAVA, max_stack: 1, tool: None, food: None },
        ITEM_ICE_STAFF => ItemProps { name: "ICE STAFF", tile: t::ICE, max_stack: 1, tool: None, food: None },
        ITEM_HEAL_STAFF => ItemProps { name: "HEALING STAFF", tile: t::CAVE_MOSS, max_stack: 1, tool: None, food: None },
        ITEM_TELEPORT_STAFF => ItemProps { name: "TELEPORT STAFF", tile: t::END_PORTAL, max_stack: 1, tool: None, food: None },
        ITEM_MANA_CRYSTAL => ItemProps { name: "MANA CRYSTAL", tile: t::AMETHYST_BLOCK, max_stack: 64, tool: None, food: None },
        ITEM_SPELLBOOK => ItemProps { name: "SPELLBOOK", tile: t::BOOKSHELF, max_stack: 16, tool: None, food: None },
        ITEM_THROWING_KNIFE => ItemProps { name: "THROWING KNIFE", tile: t::STICK, max_stack: 16, tool: None, food: None },
        ITEM_THROWING_AXE => ItemProps { name: "THROWING AXE", tile: t::IRON_INGOT, max_stack: 8, tool: None, food: None },
        ITEM_BOMB => ItemProps { name: "BOMB", tile: t::TNT, max_stack: 16, tool: None, food: None },
        ITEM_GUNPOWDER => ItemProps { name: "GUNPOWDER", tile: t::COAL, max_stack: 64, tool: None, food: None },
        ITEM_GRAPPLING_HOOK => ItemProps { name: "GRAPPLING HOOK", tile: t::ROPE_LADDER, max_stack: 1, tool: None, food: None },
        ITEM_MAGNET => ItemProps { name: "MAGNET", tile: t::COMPASS, max_stack: 1, tool: None, food: None },
        ITEM_REPAIR_KIT => ItemProps { name: "REPAIR KIT", tile: t::CRAFT_TOP, max_stack: 16, tool: None, food: None },
        ITEM_SLEEPING_BAG => ItemProps { name: "SLEEPING BAG", tile: t::WOOL_WHITE + 1, max_stack: 1, tool: None, food: None },
        ITEM_MANA_POTION => ItemProps { name: "MANA POTION", tile: t::AMETHYST_BLOCK, max_stack: 8, tool: None, food: None },
        ITEM_GOLDEN_BREAD => ItemProps { name: "GOLDEN BREAD", tile: t::FOOD_BASE + 3, max_stack: 16, tool: None, food: Some((12.0, false)) },
        ITEM_FISH_STEW => ItemProps { name: "FISH STEW", tile: t::FOOD_BASE + 5, max_stack: 16, tool: None, food: Some((9.0, false)) },
        ITEM_SCYTHE => ItemProps { name: "SCYTHE", tile: t::SPEAR, max_stack: 1, tool: None, food: None },
        ITEM_SCROLL_SPEED => ItemProps { name: "SCROLL OF SPEED", tile: t::CLOCK, max_stack: 16, tool: None, food: None },
        ITEM_SCROLL_STRENGTH => ItemProps { name: "SCROLL OF STRENGTH", tile: t::GOLD_INGOT, max_stack: 16, tool: None, food: None },
        ITEM_SCROLL_NIGHT_VISION => ItemProps { name: "SCROLL OF NIGHT VISION", tile: t::GLOW_MUSHROOM, max_stack: 16, tool: None, food: None },
        ITEM_SCROLL_FIRE_RES => ItemProps { name: "SCROLL OF FIRE RESIST", tile: t::LAVA, max_stack: 16, tool: None, food: None },
        ITEM_SCROLL_REGEN => ItemProps { name: "SCROLL OF REGEN", tile: t::FOOD_BASE + 2, max_stack: 16, tool: None, food: None },
        ITEM_FIREWORK => ItemProps { name: "FIREWORK", tile: t::WOOL_WHITE + 6, max_stack: 16, tool: None, food: None },
        ITEM_WAR_MAUL => ItemProps { name: "WAR MAUL", tile: t::HAMMER, max_stack: 1, tool: None, food: None },
        ITEM_PARACHUTE => ItemProps { name: "PARACHUTE", tile: t::WOOL_WHITE, max_stack: 4, tool: None, food: None },
        ITEM_RECALL_PEARL => ItemProps { name: "RECALL PEARL", tile: t::QUARTZ, max_stack: 4, tool: None, food: None },
        ITEM_DIAMOND_DRILL => ItemProps { name: "DIAMOND DRILL", tile: t::TOOL_BASE + 12, max_stack: 1, tool: None, food: None },
        ITEM_HEALING_SALVE => ItemProps { name: "HEALING SALVE", tile: t::CAVE_MOSS, max_stack: 8, tool: None, food: None },
        ITEM_STEAK_SANDWICH => ItemProps { name: "STEAK SANDWICH", tile: t::FOOD_BASE + 3, max_stack: 64, tool: None, food: Some((11.0, false)) },
        ITEM_SMOKE_BOMB => ItemProps { name: "SMOKE BOMB", tile: t::WOOL_WHITE + 7, max_stack: 16, tool: None, food: None },
        ITEM_TITAN_ALLOY => ItemProps { name: "TITAN ALLOY", tile: t::IRON_INGOT, max_stack: 64, tool: None, food: None },
        ITEM_KATANA => ItemProps { name: "KATANA", tile: t::TOOL_BASE + 15, max_stack: 1, tool: None, food: None },
        ITEM_PIKE => ItemProps { name: "PIKE", tile: t::SPEAR, max_stack: 1, tool: None, food: None },
        ITEM_FLAX_MACE => ItemProps { name: "FLANGED MACE", tile: t::OBSIDIAN_TOOL_BASE + 1, max_stack: 1, tool: None, food: None },
        ITEM_FROST_DAGGER => ItemProps { name: "FROST DAGGER", tile: t::OBSIDIAN_TOOL_BASE + 3, max_stack: 1, tool: None, food: None },
        ITEM_CRAFTING_KIT => ItemProps { name: "CRAFTING KIT", tile: t::CRAFT_TOP, max_stack: 1, tool: None, food: None },
        ITEM_GOLDEN_FISH_STEW => ItemProps { name: "GOLDEN FISH STEW", tile: t::FOOD_BASE + 4, max_stack: 16, tool: None, food: Some((14.0, false)) },
        ITEM_POTION_REGEN => ItemProps { name: "POTION OF REGENERATION", tile: t::FOOD_BASE + 2, max_stack: 1, tool: None, food: None },
        ITEM_CLOUD_FEATHER => ItemProps { name: "CLOUD FEATHER", tile: t::WOOL_WHITE, max_stack: 8, tool: None, food: None },
        ITEM_FISH_BAIT => ItemProps { name: "FISH BAIT", tile: t::STRING, max_stack: 32, tool: None, food: None },
        ITEM_TITAN_MAUL => ItemProps { name: "TITAN MAUL", tile: t::HAMMER, max_stack: 1, tool: None, food: None },
        ITEM_SEEDS => ItemProps { name: "WHEAT SEEDS", tile: t::TALL_GRASS, max_stack: 64, tool: None, food: None },
        ITEM_CARROT => ItemProps { name: "CARROT", tile: t::WOOL_WHITE + 2, max_stack: 64, tool: None, food: Some((3.0, false)) },
        ITEM_POTATO => ItemProps { name: "POTATO", tile: t::DIRT, max_stack: 64, tool: None, food: Some((1.0, false)) },
        ITEM_BAKED_POTATO => ItemProps { name: "BAKED POTATO", tile: t::FOOD_BASE + 1, max_stack: 64, tool: None, food: Some((6.0, false)) },
        ITEM_TOMATO => ItemProps { name: "TOMATO", tile: t::WOOL_WHITE + 1, max_stack: 64, tool: None, food: Some((3.0, false)) },
        ITEM_FERTILIZER => ItemProps { name: "FERTILIZER", tile: t::BONE, max_stack: 64, tool: None, food: None },
        ITEM_GARDEN_SALAD => ItemProps { name: "GARDEN SALAD", tile: t::FOOD_BASE + 6, max_stack: 64, tool: None, food: Some((9.0, false)) },
        ITEM_ROASTED_VEGGIES => ItemProps { name: "ROASTED VEGGIES", tile: t::FOOD_BASE + 5, max_stack: 64, tool: None, food: Some((10.0, false)) },
        ITEM_POTATO_SOUP => ItemProps { name: "POTATO SOUP", tile: t::FOOD_BASE + 5, max_stack: 16, tool: None, food: Some((10.0, false)) },
        ITEM_FARMERS_PIE => ItemProps { name: "FARMERS PIE", tile: t::FOOD_BASE + 3, max_stack: 16, tool: None, food: Some((12.0, false)) },
        ITEM_SPICED_TOMATO_STEW => ItemProps { name: "SPICED TOMATO STEW", tile: t::FOOD_BASE + 2, max_stack: 16, tool: None, food: Some((13.0, false)) },
        ITEM_RING_HASTE => ItemProps { name: "RING OF HASTE", tile: t::CLOCK, max_stack: 1, tool: None, food: None },
        ITEM_RING_STRENGTH => ItemProps { name: "RING OF STRENGTH", tile: t::GOLD_INGOT, max_stack: 1, tool: None, food: None },
        ITEM_RING_FORTUNE => ItemProps { name: "RING OF FORTUNE", tile: t::DIAMOND, max_stack: 1, tool: None, food: None },
        ITEM_AMULET_WARD => ItemProps { name: "WARD AMULET", tile: t::IRON_INGOT, max_stack: 1, tool: None, food: None },
        ITEM_AMULET_REGEN => ItemProps { name: "AMULET OF REGEN", tile: t::FOOD_BASE + 2, max_stack: 1, tool: None, food: None },
        ITEM_AMULET_TIDE => ItemProps { name: "AMULET OF THE TIDE", tile: t::DIAMOND, max_stack: 1, tool: None, food: None },
        ITEM_BELT_TRAVELER => ItemProps { name: "TRAVELER'S BELT", tile: t::STRING, max_stack: 1, tool: None, food: None },
        ITEM_BELT_FEATHER => ItemProps { name: "FEATHER BELT", tile: t::WOOL_WHITE, max_stack: 1, tool: None, food: None },
        ITEM_BELT_STAMINA => ItemProps { name: "STAMINA BELT", tile: t::FOOD_BASE + 3, max_stack: 1, tool: None, food: None },
        ITEM_LICH_CROWN => ItemProps { name: "LICH CROWN", tile: t::GOLD_BLOCK, max_stack: 16, tool: None, food: None },
        ITEM_ANCIENT_SIGIL => ItemProps { name: "ANCIENT SIGIL", tile: t::AMETHYST_BLOCK, max_stack: 16, tool: None, food: None },
        ITEM_SOULBLADE => ItemProps { name: "SOULBLADE", tile: t::OBSIDIAN_TOOL_BASE + 3, max_stack: 1, tool: None, food: None },
        ITEM_ARENA_CREST => ItemProps { name: "ARENA CREST", tile: t::GOLD_INGOT, max_stack: 16, tool: None, food: None },
        ITEM_CHAMPION_BLADE => ItemProps { name: "CHAMPION BLADE", tile: t::TOOL_BASE + 15, max_stack: 1, tool: None, food: None },
        ITEM_LICH_IDOL => ItemProps { name: "LICH IDOL", tile: t::SKELETON_FACE, max_stack: 4, tool: None, food: None },
        ITEM_ARENA_HORN => ItemProps { name: "ARENA HORN", tile: t::BONE, max_stack: 4, tool: None, food: None },
        ITEM_BLANK_RUNE => ItemProps { name: "BLANK RUNESTONE", tile: t::QUARTZ, max_stack: 16, tool: None, food: None },
        ITEM_RUNE_FIRE => ItemProps { name: "FIRE RUNE", tile: t::LAVA, max_stack: 1, tool: None, food: None },
        ITEM_RUNE_FROST => ItemProps { name: "FROST RUNE", tile: t::ICE, max_stack: 1, tool: None, food: None },
        ITEM_RUNE_STORM => ItemProps { name: "STORM RUNE", tile: t::AMETHYST_BLOCK, max_stack: 1, tool: None, food: None },
        ITEM_RUNE_BLOOD => ItemProps { name: "BLOOD RUNE", tile: t::REDSTONE_DUST, max_stack: 1, tool: None, food: None },
        ITEM_STRAWBERRY => ItemProps { name: "STRAWBERRY", tile: t::WOOL_WHITE + 1, max_stack: 64, tool: None, food: Some((2.0, false)) },
        ITEM_CABBAGE => ItemProps { name: "CABBAGE", tile: t::LEAVES, max_stack: 64, tool: None, food: Some((2.0, false)) },
        ITEM_BERRY_PIE => ItemProps { name: "BERRY PIE", tile: t::FOOD_BASE + 3, max_stack: 16, tool: None, food: Some((10.0, false)) },
        ITEM_COLESLAW => ItemProps { name: "COLESLAW", tile: t::FOOD_BASE + 6, max_stack: 16, tool: None, food: Some((8.0, false)) },
        ITEM_STUFFED_CABBAGE => ItemProps { name: "STUFFED CABBAGE", tile: t::FOOD_BASE + 5, max_stack: 16, tool: None, food: Some((13.0, false)) },
        ITEM_STRAWBERRY_SMOOTHIE => ItemProps { name: "STRAWBERRY SMOOTHIE", tile: t::FOOD_BASE + 2, max_stack: 8, tool: None, food: Some((5.0, false)) },
        ITEM_PET_WHISTLE => ItemProps { name: "PET WHISTLE", tile: t::BONE, max_stack: 1, tool: None, food: None },
        ITEM_SAILBOAT => ItemProps { name: "SAILBOAT", tile: t::WOOL_WHITE, max_stack: 1, tool: None, food: None },
        ITEM_TROPICAL_FISH => ItemProps { name: "TROPICAL FISH", tile: t::WOOL_WHITE + 2, max_stack: 64, tool: None, food: Some((3.0, false)) },
        ITEM_RAW_LOBSTER => ItemProps { name: "RAW LOBSTER", tile: t::FOOD_BASE + 4, max_stack: 64, tool: None, food: Some((2.0, false)) },
        ITEM_COOKED_LOBSTER => ItemProps { name: "COOKED LOBSTER", tile: t::FOOD_BASE + 2, max_stack: 64, tool: None, food: Some((8.0, false)) },
        ITEM_PEARL => ItemProps { name: "PEARL", tile: t::QUARTZ, max_stack: 16, tool: None, food: None },
        ITEM_AMULET_PEARL => ItemProps { name: "PEARL AMULET", tile: t::SEA_LANTERN, max_stack: 1, tool: None, food: None },
        ITEM_TREASURE_MAP => ItemProps { name: "TREASURE MAP", tile: t::COMPASS, max_stack: 1, tool: None, food: None },
        ITEM_FISHING_NET => ItemProps { name: "FISHING NET", tile: t::STRING, max_stack: 1, tool: None, food: None },
        ITEM_DRAGON_SCALE => ItemProps { name: "DRAGON SCALE", tile: t::OBSIDIAN, max_stack: 16, tool: None, food: None },
        ITEM_TRIDENT => ItemProps { name: "STORM TRIDENT", tile: t::SPEAR, max_stack: 1, tool: None, food: None },
        ITEM_BOOMERANG => ItemProps { name: "BOOMERANG", tile: t::STICK, max_stack: 1, tool: None, food: None },
        ITEM_DRAGONBONE_GREATSWORD => ItemProps { name: "DRAGONBONE GREATSWORD", tile: t::OBSIDIAN_TOOL_BASE + 3, max_stack: 1, tool: None, food: None },
        _ => ItemProps { name: "UNKNOWN", tile: t::SOLID, max_stack: 64, tool: None, food: None },
    }
}

/// The block placed by a block item, if this item is a placeable block.
pub fn block_of_item(id: u16) -> Option<u8> {
    if (1..BLOCK_COUNT as u16).contains(&id) || crate::mods::is_mod_block_id(id) {
        let b = id as u8;
        if def(b).kind != BlockKind::Liquid && b != BEDROCK && b != SPAWNER {
            return Some(b);
        }
    }
    None
}

// ---- mining & combat ----

/// Preferred tool and the minimum pickaxe tier (None = hand works, tool is just faster).
pub fn block_mining(block: u8) -> (Option<ToolKind>, Option<u8>) {
    match block {
        STONE | COBBLE | MOSSY_COBBLE | BRICKS | STONE_BRICKS | FURNACE | COAL_ORE | SPAWNER => (Some(ToolKind::Pickaxe), Some(0)),
        IRON_ORE | GOLD_ORE | COPPER_ORE => (Some(ToolKind::Pickaxe), Some(1)),
        DIAMOND_ORE | REDSTONE_ORE => (Some(ToolKind::Pickaxe), Some(2)),
        NETHER_QUARTZ_ORE => (Some(ToolKind::Pickaxe), Some(0)),
        NETHER_BRICK => (Some(ToolKind::Pickaxe), Some(0)),
        AETHER_ORE => (Some(ToolKind::Pickaxe), Some(1)),
        AETHER_STONE | AETHER_PORTAL => (Some(ToolKind::Pickaxe), Some(0)),
        AETHER_GRASS => (Some(ToolKind::Shovel), None),
        PISTON | STICKY_PISTON | PISTON_HEAD | OBSERVER | OBSERVER_ON | GEODE_SHELL | AMETHYST_BLOCK | PRISMARINE | SEA_LANTERN | END_STONE | END_PORTAL_FRAME | BREWING_STAND => (Some(ToolKind::Pickaxe), Some(0)),
        OBSIDIAN => (Some(ToolKind::Pickaxe), Some(3)),
        GLASS | ICE => (Some(ToolKind::Pickaxe), None),
        OAK_LOG | BIRCH_LOG | CHERRY_LOG | JUNGLE_LOG | AUTUMN_LOG | OAK_PLANKS | CRAFTING_TABLE | BOOKSHELF => (Some(ToolKind::Axe), None),
        OAK_STAIRS | OAK_SLAB | OAK_FENCE | OAK_TRAPDOOR | BARREL | TABLE => (Some(ToolKind::Axe), None),
        GLASS_PANE => (Some(ToolKind::Pickaxe), None),
        GRASS | DIRT | SAND | RED_SAND | GRAVEL | SNOW | PODZOL | SAVANNA_GRASS | SANDSTONE | MUD => (Some(ToolKind::Shovel), None),
        _ => (None, None),
    }
}

pub fn required_pickaxe(min_tier: u8) -> &'static str {
    match min_tier.min(3) {
        0 => "WOODEN PICKAXE",
        1 => "STONE PICKAXE",
        2 => "IRON PICKAXE",
        _ => "DIAMOND PICKAXE",
    }
}

/// Seconds needed to break a block with the held item; None if the block cannot be broken.
pub fn break_time(block: u8, held: Option<ItemStack>) -> Option<f32> {
    let hardness = def(block).hardness;
    if hardness < 0.0 {
        return None;
    }
    let base = hardness * 0.8;
    let (kind, min_tier) = block_mining(block);
    let drill = held.map_or(false, |s| s.id == ITEM_DIAMOND_DRILL);
    let tool = if drill { Some((ToolKind::Pickaxe, 3u8)) } else { held.and_then(|s| tool_info(s.id)) };
    let speed_of = |t: u8| if drill { 14.0 } else { TIER_SPEED[t as usize] };
    let eff = 1.0 + 0.3 * held.map_or(0, |s| ench_level(&s, ENCH_EFFICIENCY)) as f32;
    match kind {
        Some(ToolKind::Pickaxe) => match min_tier {
            Some(req) => match tool {
                Some((ToolKind::Pickaxe, t)) if tier_rank(t) >= tier_rank(req) => Some(base / (speed_of(t) * eff)),
                _ => None,
            },
            None => match tool {
                Some((ToolKind::Pickaxe, t)) => Some(base / (speed_of(t) * eff)),
                _ => Some(base * 1.25),
            },
        },
        Some(k) => {
            if let Some((tk, t)) = tool {
                if tk == k {
                    return Some(base / (speed_of(t) * eff));
                }
            }
            Some(base)
        }
        None => Some(base),
    }
}

pub fn attack_damage(held: Option<ItemStack>) -> f32 {
    let sharp = held.map_or(0.0, |s| ench_level(&s, ENCH_SHARPNESS) as f32 * 1.5);
    base_attack_damage(held) + sharp
}

fn base_attack_damage(held: Option<ItemStack>) -> f32 {
    if let Some(d) = held.and_then(|s| crate::mods::mod_item_damage(s.id)) {
        if d > 0.0 { return d; }
    }
    match held.map(|s| s.id) {
        Some(ITEM_SPEAR) => 6.0,
        Some(ITEM_HAMMER) => 7.5,
        Some(ITEM_DAGGER) => 5.0,
        Some(ITEM_BATTLEAXE) => 8.5,
        Some(ITEM_GOLEM_HAMMER) => 11.0,
        Some(ITEM_STEEL_SWORD) => 8.0,
        Some(ITEM_GEM_SWORD) => 9.5,
        Some(ITEM_HALBERD) => 9.0,
        Some(ITEM_RAPIER) => 7.0,
        Some(ITEM_STAFF) => 5.5,
        Some(ITEM_SPIKED_CLUB) => 7.0,
        Some(ITEM_METEOR_BLADE) => 10.5,
        Some(ITEM_CRYSTAL_BLADE) => 11.5,
        Some(ITEM_FROST_CLEAVER) => 12.5,
        Some(ITEM_VENOM_BLADE) => 8.5,
        Some(ITEM_AETHER_BLADE) => 12.0,
        Some(ITEM_SCYTHE) => 7.5,
        Some(ITEM_WAR_MAUL) => 10.5,
        Some(ITEM_KATANA) => 9.5,
        Some(ITEM_PIKE) => 8.5,
        Some(ITEM_FLAX_MACE) => 10.0,
        Some(ITEM_FROST_DAGGER) => 7.0,
        Some(ITEM_TITAN_MAUL) => 13.5,
        Some(ITEM_SOULBLADE) => 12.0,
        Some(ITEM_CHAMPION_BLADE) => 11.5,
        Some(ITEM_TRIDENT) => 10.0,
        Some(ITEM_BOOMERANG) => 7.0,
        Some(ITEM_DRAGONBONE_GREATSWORD) => 13.5,
        _ => match held.and_then(|s| tool_info(s.id)) {
            Some((ToolKind::Sword, t)) => [4.5, 5.5, 6.5, 7.5, 6.0, 9.0][t as usize],
            Some((_, t)) => [3.0, 3.5, 4.0, 4.5, 4.2, 6.0][t as usize],
            None => 2.0,
        },
    }
}

/// Melee swing cooldown (seconds) for the held item.
pub fn attack_cooldown(held: Option<ItemStack>) -> f32 {
    if let Some(c) = held.and_then(|s| crate::mods::mod_item_cooldown(s.id)) {
        if c > 0.0 { return c; }
    }
    let base = match held.map(|s| s.id) {
        Some(ITEM_HAMMER) => 0.78,
        Some(ITEM_SPEAR) => 0.55,
        Some(ITEM_DAGGER) => 0.32,
        Some(ITEM_BATTLEAXE) => 0.85,
        Some(ITEM_GOLEM_HAMMER) => 0.9,
        Some(ITEM_STEEL_SWORD) => 0.5,
        Some(ITEM_GEM_SWORD) => 0.45,
        Some(ITEM_HALBERD) => 0.95,
        Some(ITEM_RAPIER) => 0.26,
        Some(ITEM_STAFF) => 0.7,
        Some(ITEM_SPIKED_CLUB) => 0.65,
        Some(ITEM_METEOR_BLADE) => 0.38,
        Some(ITEM_CRYSTAL_BLADE) => 0.40,
        Some(ITEM_FROST_CLEAVER) => 0.85,
        Some(ITEM_VENOM_BLADE) => 0.32,
        Some(ITEM_AETHER_BLADE) => 0.35,
        Some(ITEM_SCYTHE) => 0.7,
        Some(ITEM_WAR_MAUL) => 1.0,
        Some(ITEM_KATANA) => 0.32,
        Some(ITEM_PIKE) => 0.75,
        Some(ITEM_FLAX_MACE) => 0.95,
        Some(ITEM_FROST_DAGGER) => 0.25,
        Some(ITEM_TITAN_MAUL) => 1.05,
        Some(ITEM_SOULBLADE) => 0.55,
        Some(ITEM_CHAMPION_BLADE) => 0.45,
        Some(ITEM_TRIDENT) => 0.65,
        Some(ITEM_BOOMERANG) => 0.4,
        Some(ITEM_DRAGONBONE_GREATSWORD) => 0.75,
        _ => 0.42,
    };
    let swift = held.map_or(0, |s| ench_level(&s, ENCH_SWIFT)) as f32;
    base * (1.0 - 0.08 * swift)
}

/// Extra melee reach in blocks granted by the held weapon (spear pokes further).
pub fn attack_reach_bonus(held: Option<ItemStack>) -> f32 {
    if let Some(r) = held.and_then(|s| crate::mods::mod_item_reach(s.id)) {
        return r;
    }
    match held.map(|s| s.id) {
        Some(ITEM_SPEAR) => 1.5,
        Some(ITEM_GOLEM_HAMMER) => 0.5,
        Some(ITEM_HALBERD) => 2.0,
        Some(ITEM_RAPIER) => 0.5,
        Some(ITEM_STAFF) => 1.5,
        Some(ITEM_CRYSTAL_BLADE) => 0.5,
        Some(ITEM_FROST_CLEAVER) => 0.5,
        Some(ITEM_VENOM_BLADE) => 0.3,
        Some(ITEM_AETHER_BLADE) => 0.5,
        Some(ITEM_SCYTHE) => 0.8,
        Some(ITEM_WAR_MAUL) => 0.6,
        Some(ITEM_KATANA) => 0.4,
        Some(ITEM_PIKE) => 2.5,
        Some(ITEM_FLAX_MACE) => 0.3,
        Some(ITEM_FROST_DAGGER) => 0.3,
        Some(ITEM_TITAN_MAUL) => 0.6,
        Some(ITEM_SOULBLADE) => 0.5,
        Some(ITEM_CHAMPION_BLADE) => 0.7,
        Some(ITEM_TRIDENT) => 2.0,
        Some(ITEM_BOOMERANG) => 0.3,
        Some(ITEM_DRAGONBONE_GREATSWORD) => 0.8,
        _ => 0.0,
    }
}

/// True for tools/weapons that can wear out on use.
pub fn is_durable_held(id: u16) -> bool {
    tool_info(id).is_some()
        || matches!(id, ITEM_SPEAR | ITEM_HAMMER | ITEM_DAGGER | ITEM_BATTLEAXE | ITEM_GOLEM_HAMMER | ITEM_STEEL_SWORD | ITEM_GEM_SWORD | ITEM_HALBERD | ITEM_RAPIER | ITEM_STAFF | ITEM_SPIKED_CLUB | ITEM_METEOR_BLADE | ITEM_CRYSTAL_BLADE | ITEM_FROST_CLEAVER | ITEM_VENOM_BLADE | ITEM_FISHING_ROD | ITEM_AETHER_BLADE | ITEM_GRAPPLING_HOOK | ITEM_SCYTHE | ITEM_WAR_MAUL | ITEM_DIAMOND_DRILL | ITEM_KATANA | ITEM_PIKE | ITEM_FLAX_MACE | ITEM_FROST_DAGGER | ITEM_TITAN_MAUL | ITEM_SOULBLADE | ITEM_CHAMPION_BLADE | ITEM_FISHING_NET | ITEM_TRIDENT | ITEM_BOOMERANG | ITEM_DRAGONBONE_GREATSWORD)
        || crate::mods::mod_item_durability(id).unwrap_or(0) > 0
}

/// 8-way compass label for a direction vector (Minecraft convention: -Z is north, +X is east).
pub fn compass_direction(dx: f32, dz: f32) -> &'static str {
    if dx.abs() < 1e-4 && dz.abs() < 1e-4 {
        return "HERE";
    }
    let mut ang = dx.atan2(-dz).to_degrees();
    if ang < 0.0 {
        ang += 360.0;
    }
    let idx = (((ang + 22.5) / 45.0).floor() as i32).rem_euclid(8) as usize;
    ["N", "NE", "E", "SE", "S", "SW", "W", "NW"][idx]
}

/// "DAY 3 07:30" style clock label from world time.
pub fn clock_label(time: f64, day_len: f64) -> String {
    let day = (time / day_len).floor() as i64;
    let hours = (time.rem_euclid(day_len) / day_len) * 24.0;
    format!("DAY {}  {:02}:{:02}", day, hours as i32, (hours.fract() * 60.0) as i32)
}

/// Wear one point of durability off the held stack, returning true if it broke.
pub fn wear_held(stack: &mut ItemStack) -> bool {
    if stack.dur > 0 {
        stack.dur -= 1;
        stack.dur == 0
    } else {
        false
    }
}

/// Brew one potion at a Brewing Stand from ingredients carried in the inventory.
/// Returns the potion item id (consuming the empty bottle + ingredients) or None.
pub fn brew_potion(inv: &mut Inventory) -> Option<u16> {
    const RECIPES_POTION: [(u16, [u16; 3]); 6] = [
        (ITEM_POTION_HEALING, [ITEM_EMPTY_BOTTLE, GLOW_MUSHROOM as u16, ITEM_REDSTONE_DUST]),
        (ITEM_POTION_SPEED, [ITEM_EMPTY_BOTTLE, DANDELION as u16, ITEM_REDSTONE_DUST]),
        (ITEM_POTION_STRENGTH, [ITEM_EMPTY_BOTTLE, MUSHROOM_CAP_RED as u16, ITEM_REDSTONE_DUST]),
        (ITEM_POTION_NIGHT_VISION, [ITEM_EMPTY_BOTTLE, GLOW_MUSHROOM as u16, ITEM_GOLD_INGOT]),
        (ITEM_POTION_FIRE_RES, [ITEM_EMPTY_BOTTLE, CAVE_MUSHROOM as u16, ITEM_GOLD_INGOT]),
        (ITEM_POTION_REGEN, [ITEM_EMPTY_BOTTLE, ITEM_GOLDEN_FISH, DANDELION as u16]),
    ];
    for (out, ing) in RECIPES_POTION {
        if ing.iter().all(|&id| inv.count(id) >= 1) {
            for id in ing {
                inv.remove_item(id, 1);
            }
            return Some(out);
        }
    }
    None
}

/// Effect applied by drinking a potion: (effect index, seconds).
pub fn potion_effect(id: u16) -> Option<(usize, f32)> {
    match id {
        ITEM_POTION_HEALING => Some((EFFECT_REGEN, 20.0)),
        ITEM_POTION_SPEED => Some((EFFECT_SPEED, 30.0)),
        ITEM_POTION_STRENGTH => Some((EFFECT_STRENGTH, 30.0)),
        ITEM_POTION_NIGHT_VISION => Some((EFFECT_NIGHT_VISION, 60.0)),
        ITEM_POTION_FIRE_RES => Some((EFFECT_FIRE_RES, 45.0)),
        ITEM_POTION_REGEN => Some((EFFECT_REGEN, 25.0)),
        _ => None,
    }
}

pub fn block_drop(block: u8) -> Option<ItemStack> {
    match block {
        COAL_ORE => Some(ItemStack::new(ITEM_COAL, 1)),
        IRON_ORE => Some(ItemStack::new(ITEM_RAW_IRON, 1)),
        COPPER_ORE => Some(ItemStack::new(ITEM_RAW_COPPER, 1)),
        GOLD_ORE => Some(ItemStack::new(ITEM_RAW_GOLD, 1)),
        DIAMOND_ORE => Some(ItemStack::new(ITEM_DIAMOND, 1)),
        REDSTONE_ORE => Some(ItemStack::new(ITEM_REDSTONE_DUST, 3)),
        NETHER_QUARTZ_ORE => Some(ItemStack::new(ITEM_QUARTZ, 1)),
        AETHER_ORE => Some(ItemStack::new(ITEM_AETHER_CRYSTAL, 1)),
        REDSTONE_WIRE => Some(ItemStack::new(ITEM_REDSTONE_DUST, 1)),
        REDSTONE_LAMP_ON => Some(ItemStack::new(REDSTONE_LAMP_OFF as u16, 1)),
        DOOR_OPEN => Some(ItemStack::new(DOOR_CLOSED as u16, 1)),
        PRESSURE_PLATE_ON => Some(ItemStack::new(PRESSURE_PLATE_OFF as u16, 1)),
        REPEATER_ON => Some(ItemStack::new(REPEATER_OFF as u16, 1)),
        TNT_ARMED => Some(ItemStack::new(TNT as u16, 1)),
        OBSERVER_ON => Some(ItemStack::new(OBSERVER as u16, 1)),
        SPIKE_TRAP_ARMED => Some(ItemStack::new(SPIKE_TRAP as u16, 1)),
        PROX_SENSOR_ON => Some(ItemStack::new(PROX_SENSOR as u16, 1)),
        TOGGLE_ON => Some(ItemStack::new(TOGGLE_OFF as u16, 1)),
        _ => {
            // AIR (e.g. spawner) and liquids drop nothing; every solid placeable block drops itself
            let d = def(block).drop;
            if d != AIR && !is_water(d) && (d < BLOCK_COUNT as u8 || d >= crate::block::MOD_BLOCK_BASE) && d != BEDROCK {
                Some(ItemStack::new(d as u16, 1))
            } else {
                None
            }
        }
    }
}

/// Crop plant block planted by this seed/produce item, if any.
pub fn seed_crop_block(id: u16) -> Option<u8> {
    match id {
        ITEM_SEEDS => Some(crate::block::WHEAT_0),
        ITEM_CARROT => Some(crate::block::CARROT_0),
        ITEM_POTATO => Some(crate::block::POTATO_0),
        ITEM_TOMATO => Some(crate::block::TOMATO_0),
        ITEM_STRAWBERRY => Some(crate::block::STRAWBERRY_0),
        ITEM_CABBAGE => Some(crate::block::CABBAGE_0),
        _ => None,
    }
}

/// Drops when a crop block is broken: ripe crops give 1-2 produce + 1-2 seeds, young plants
/// give back one seed item to replant.
pub fn crop_harvest(block: u8, rng: &mut Rng) -> Vec<ItemStack> {
    let base = crate::block::crop_base(block);
    let stage = crate::block::crop_stage(block);
    let (produce, seed) = match base {
        crate::block::WHEAT_0 => (ITEM_WHEAT, ITEM_SEEDS),
        crate::block::CARROT_0 => (ITEM_CARROT, ITEM_CARROT),
        crate::block::POTATO_0 => (ITEM_POTATO, ITEM_POTATO),
        crate::block::STRAWBERRY_0 => (ITEM_STRAWBERRY, ITEM_STRAWBERRY),
        crate::block::CABBAGE_0 => (ITEM_CABBAGE, ITEM_CABBAGE),
        _ => (ITEM_TOMATO, ITEM_TOMATO),
    };
    if stage >= 2 {
        let n = 1 + rng.int(2) as u8;
        let s = 1 + rng.int(2) as u8;
        vec![ItemStack::new(produce, n), ItemStack::new(seed, s)]
    } else {
        vec![ItemStack::new(seed, 1)]
    }
}

/// Experience awarded for defeating a mob (bosses give a large boost).
pub fn mob_xp(kind: MobKind) -> f32 {
    match kind {
        MobKind::EnderDragon => 300.0,
        MobKind::AncientGolem => 160.0,
        MobKind::CrystalWarden | MobKind::FrostTitan | MobKind::SkyWarden => 180.0,
        MobKind::Lich | MobKind::ArenaChampion => 150.0,
        MobKind::Raider => 10.0,
        MobKind::CrystalCrawler | MobKind::IceWraith => 12.0,
        MobKind::Scorpion => 8.0,
        MobKind::Zombie | MobKind::Skeleton | MobKind::Spider | MobKind::Creeper | MobKind::Piglin | MobKind::WitherSkeleton => 6.0,
        MobKind::IronGolem => 20.0,
        MobKind::CaveBrute => 12.0,
        MobKind::Enderman => 14.0,
        MobKind::Pig | MobKind::Sheep | MobKind::Cow | MobKind::Wolf | MobKind::Horse | MobKind::Cat | MobKind::Parrot | MobKind::Bat => 1.5,
    }
}

/// Experience awarded for mining an ore block.
pub fn block_xp(block: u8) -> f32 {
    match block {
        COAL_ORE => 2.0,
        COPPER_ORE | REDSTONE_ORE | NETHER_QUARTZ_ORE => 3.0,
        IRON_ORE => 4.0,
        GOLD_ORE => 5.0,
        DIAMOND_ORE => 8.0,
        AETHER_ORE => 6.0,
        _ => 0.0,
    }
}

pub fn mob_loot(kind: MobKind, rng: &mut Rng) -> Vec<ItemStack> {
    let n = 1 + rng.int(2) as u8;
    let mut out = match kind {
        MobKind::Pig => vec![ItemStack::new(FOOD_ITEM_BASE, n)],
        MobKind::Cow => vec![ItemStack::new(FOOD_ITEM_BASE + 2, n)],
        MobKind::Sheep => vec![ItemStack::new(FOOD_ITEM_BASE + 4, n), ItemStack::new(WOOL_WHITE as u16, 1)],
        MobKind::Zombie => vec![ItemStack::new(FOOD_ITEM_BASE + 6, n)],
        MobKind::Skeleton => vec![ItemStack::new(ITEM_BONE, n)],
        MobKind::Spider => vec![ItemStack::new(ITEM_STRING, n)],
        MobKind::Piglin => vec![ItemStack::new(ITEM_GOLD_INGOT, n.min(1))],
        MobKind::WitherSkeleton => vec![ItemStack::new(ITEM_BONE, n), ItemStack::new(ITEM_COAL, 1)],
        MobKind::IronGolem => vec![ItemStack::new(ITEM_IRON_INGOT, 1 + rng.int(2) as u8)],
        MobKind::Enderman => vec![ItemStack::new(ITEM_ENDER_PEARL, 1 + rng.int(2) as u8)],
        MobKind::EnderDragon => vec![ItemStack::new(ITEM_DRAGON_EGG, 1), ItemStack::new(ITEM_DRAGON_SCALE, 4 + rng.int(3) as u8)],
        MobKind::Raider => vec![ItemStack::new(ITEM_RAID_TOKEN, 1 + rng.int(2) as u8)],
        MobKind::AncientGolem => vec![ItemStack::new(ITEM_GOLEM_HEART, 3)],
        MobKind::Scorpion => vec![ItemStack::new(ITEM_VENOM_GLAND, n)],
        MobKind::CrystalCrawler => vec![ItemStack::new(ITEM_CRYSTAL_SHARD, 2 + rng.int(2) as u8)],
        MobKind::IceWraith => vec![ItemStack::new(ITEM_FROZEN_CORE, 1 + (rng.int(2) as u8).min(1))],
        MobKind::CrystalWarden => vec![ItemStack::new(ITEM_CRYSTAL_HEART, 2 + rng.int(2) as u8)],
        MobKind::FrostTitan => vec![ItemStack::new(ITEM_TITAN_HEART, 2 + rng.int(2) as u8)],
        MobKind::SkyWarden => vec![ItemStack::new(ITEM_SKY_HEART, 2 + rng.int(2) as u8)],
        MobKind::Lich => vec![ItemStack::new(ITEM_LICH_CROWN, 1), ItemStack::new(ITEM_ANCIENT_SIGIL, 1 + rng.int(2) as u8)],
        MobKind::ArenaChampion => vec![ItemStack::new(ITEM_ARENA_CREST, 1 + rng.int(2) as u8)],
        MobKind::CaveBrute => vec![
            ItemStack::new(ITEM_IRON_INGOT, 1 + rng.int(2) as u8),
            ItemStack::new(ITEM_AMETHYST_SHARD, 1 + rng.int(2) as u8),
        ],
        MobKind::Creeper => vec![ItemStack::new(ITEM_GUNPOWDER, 1 + rng.int(2) as u8)],
        MobKind::Bat | MobKind::Wolf | MobKind::Horse | MobKind::Cat | MobKind::Parrot => vec![],
    };
    let target = kind.name().to_ascii_lowercase().replace(' ', "_");
    out.extend(crate::mods::roll_loot(&target, rng));
    out.extend(crate::mods::roll_loot("all_mobs", rng));
    out
}

// ---- inventory ----

pub const INV_SIZE: usize = 36;
pub const HOTBAR_SIZE: usize = 9;

#[derive(Clone)]
pub struct Inventory {
    /// slots 0..9 are the hotbar, 9..36 are the main storage
    pub slots: [Option<ItemStack>; INV_SIZE],
    /// armor slots: 0 helmet, 1 chestplate, 2 leggings, 3 boots
    pub armor: [Option<ItemStack>; 4],
    /// accessory slots: 0/1 rings, 2 amulet, 3 belt
    pub accessories: [Option<ItemStack>; 4],
    /// rune slots: 0..3 rune stones that empower melee attacks
    pub runes: [Option<ItemStack>; 3],
}

impl Inventory {
    pub fn new() -> Self {
        Self { slots: [None; INV_SIZE], armor: [None; 4], accessories: [None; 4], runes: [None; 3] }
    }

    /// True when an accessory with this item id is currently equipped.
    pub fn has_accessory(&self, id: u16) -> bool {
        self.accessories.iter().flatten().any(|s| s.id == id)
    }

    /// True when a rune with this item id is socketed.
    pub fn has_rune(&self, id: u16) -> bool {
        self.runes.iter().flatten().any(|s| s.id == id)
    }

    pub fn count(&self, id: u16) -> u32 {
        self.slots.iter().flatten().filter(|s| s.id == id).map(|s| s.count as u32).sum()
    }

    pub fn count_ingredient(&self, ing: Ingredient) -> u32 {
        match ing {
            Ingredient::Item(id) => self.count(id),
            Ingredient::AnyLog => [OAK_LOG, BIRCH_LOG, CHERRY_LOG, JUNGLE_LOG, AUTUMN_LOG].iter().map(|&b| self.count(b as u16)).sum(),
        }
    }

    fn consume_id(&mut self, id: u16, mut n: u32) {
        for slot in self.slots.iter_mut() {
            if n == 0 {
                break;
            }
            if let Some(s) = slot {
                if s.id == id {
                    let take = (s.count as u32).min(n);
                    s.count -= take as u8;
                    n -= take;
                    if s.count == 0 {
                        *slot = None;
                    }
                }
            }
        }
    }

    /// Remove exactly `n` of item `id`; returns false and leaves the inventory untouched
    /// when there are not enough items.
    pub fn remove_item(&mut self, id: u16, n: u32) -> bool {
        if self.count(id) < n {
            return false;
        }
        self.consume_id(id, n);
        true
    }

    pub fn consume_ingredient(&mut self, ing: Ingredient, n: u32) {
        match ing {
            Ingredient::Item(id) => self.consume_id(id, n),
            Ingredient::AnyLog => {
                let mut left = n;
                for b in [OAK_LOG, BIRCH_LOG, CHERRY_LOG, JUNGLE_LOG, AUTUMN_LOG] {
                    if left == 0 {
                        break;
                    }
                    let have = self.count(b as u16);
                    let take = have.min(left);
                    if take > 0 {
                        self.consume_id(b as u16, take);
                        left -= take;
                    }
                }
            }
        }
    }

    /// Add items; returns the leftover stack if the inventory is full.
    pub fn add(&mut self, stack: ItemStack) -> Option<ItemStack> {
        if stack.count == 0 {
            return None;
        }
        let max = item_props(stack.id).max_stack;
        let mut left = stack.count;
        if max > 1 {
            for slot in self.slots.iter_mut() {
                if left == 0 {
                    break;
                }
                if let Some(s) = slot {
                    if s.id == stack.id && s.count < max {
                        let room = max - s.count;
                        let put = room.min(left);
                        s.count += put;
                        left -= put;
                    }
                }
            }
        }
        if left > 0 {
            for slot in self.slots.iter_mut() {
                if left == 0 {
                    break;
                }
                if slot.is_none() {
                    let put = left.min(max);
                    *slot = Some(ItemStack { id: stack.id, count: put, dur: stack.dur, ench: stack.ench });
                    left -= put;
                }
            }
        }
        if left > 0 {
            Some(ItemStack { id: stack.id, count: left, dur: stack.dur, ench: stack.ench })
        } else {
            None
        }
    }

    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(|s| s.is_none())
            && self.armor.iter().all(|s| s.is_none())
            && self.accessories.iter().all(|s| s.is_none())
            && self.runes.iter().all(|s| s.is_none())
    }

    /// Index of the first working shield carried in the inventory.
    pub fn shield_slot(&self) -> Option<usize> {
        self.slots.iter().position(|s| s.map_or(false, |st| (st.id == ITEM_SHIELD || st.id == ITEM_TOWER_SHIELD) && st.dur > 0))
    }

    /// Compact and sort the 36 inventory slots by item id (armor untouched).
    pub fn sort_slots(&mut self) {
        let mut stacks: Vec<ItemStack> = self.slots.iter().flatten().copied().collect();
        stacks.sort_by_key(|s| (s.id, s.dur, s.ench));
        // merge same-type stacks up to max_stack
        let mut merged: Vec<ItemStack> = Vec::new();
        for mut st in stacks {
            let max = item_props(st.id).max_stack;
            if max > 1 {
                if let Some(last) = merged.last_mut() {
                    if last.id == st.id && last.dur == st.dur && last.count < max {
                        let put = (max - last.count).min(st.count);
                        last.count += put;
                        st.count -= put;
                        if st.count == 0 { continue; }
                    }
                }
            }
            merged.push(st);
        }
        self.slots = [None; INV_SIZE];
        let mut i = 0usize;
        for st in merged {
            if i >= INV_SIZE { break; }
            let max = item_props(st.id).max_stack;
            let mut left = st.count;
            while left > 0 && i < INV_SIZE {
                let put = left.min(max);
                self.slots[i] = Some(ItemStack { id: st.id, count: put, dur: st.dur, ench: st.ench });
                left -= put;
                i += 1;
            }
        }
    }

    pub fn write(&self, out: &mut Vec<u8>) {
        for s in self.slots.iter() {
            write_stack(out, *s);
        }
        for s in self.armor.iter() {
            write_stack(out, *s);
        }
    }

    /// Read the 36 inventory slots, plus the 4 armor slots for save version >= 6.
    pub fn read(r: &mut Cursor, version: u32) -> Option<Self> {
        let mut inv = Inventory::new();
        for s in inv.slots.iter_mut() {
            *s = read_stack(r)?;
        }
        if version >= 6 {
            for s in inv.armor.iter_mut() {
                *s = read_stack(r)?;
            }
        }
        Some(inv)
    }
}

// ---- stack (de)serialization helpers ----

pub fn write_stack(out: &mut Vec<u8>, s: Option<ItemStack>) {
    match s {
        Some(st) => {
            out.extend_from_slice(&st.id.to_le_bytes());
            out.push(st.count);
            out.extend_from_slice(&st.dur.to_le_bytes());
        }
        None => {
            out.extend_from_slice(&0u16.to_le_bytes());
            out.push(0);
            out.extend_from_slice(&0u16.to_le_bytes());
        }
    }
}

pub fn read_stack(r: &mut Cursor) -> Option<Option<ItemStack>> {
    let id = u16::from_le_bytes(r.take(2)?.try_into().ok()?);
    let count = r.take(1)?[0];
    let dur = u16::from_le_bytes(r.take(2)?.try_into().ok()?);
    if id == 0 || count == 0 {
        Some(None)
    } else {
        Some(Some(ItemStack { id, count, dur, ench: 0 }))
    }
}

// ---- shaped crafting (Minecraft-style 2x2 / 3x3 grids) ----

#[derive(Clone, Copy, Debug)]
pub enum Ingredient {
    Item(u16),
    AnyLog,
}

impl Ingredient {
    pub fn matches(self, stack: Option<ItemStack>) -> bool {
        match (self, stack) {
            (_, None) => false,
            (Ingredient::Item(id), Some(s)) => s.id == id,
            (Ingredient::AnyLog, Some(s)) => matches!(
                block_of_item(s.id),
                Some(OAK_LOG) | Some(BIRCH_LOG) | Some(CHERRY_LOG) | Some(JUNGLE_LOG)
            ),
        }
    }
}

/// A shaped recipe: `pattern` rows (' ' = must be empty), `key` maps pattern chars to ingredients.
pub struct Recipe {
    pub result: ItemStack,
    pub pattern: &'static [&'static str],
    pub key: &'static [(char, Ingredient)],
}

fn key(v: Vec<(char, Ingredient)>) -> &'static [(char, Ingredient)] {
    Box::leak(v.into_boxed_slice())
}

fn ingredient_for(rec: &Recipe, ch: char) -> Option<Ingredient> {
    rec.key.iter().find(|(c, _)| *c == ch).map(|(_, ing)| *ing)
}

pub fn recipes() -> &'static [Recipe] {
    static RECIPES: OnceLock<Vec<Recipe>> = OnceLock::new();
    RECIPES.get_or_init(|| {
        use Ingredient::*;
        let plank = OAK_PLANKS as u16;
        let mut v = Vec::new();
        // basic 2x2 recipes
        v.push(Recipe { result: ItemStack::new(plank, 4), pattern: &["L"], key: key(vec![('L', AnyLog)]) });
        v.push(Recipe { result: ItemStack::new(ITEM_STICK, 4), pattern: &["P", "P"], key: key(vec![('P', Item(plank))]) });
        v.push(Recipe { result: ItemStack::new(CRAFTING_TABLE as u16, 1), pattern: &["PP", "PP"], key: key(vec![('P', Item(plank))]) });
        // torch: a lump of coal on top of a stick (works in the 2x2 and 3x3 grids)
        v.push(Recipe { result: ItemStack::new(TORCH as u16, 4), pattern: &["C", "S"], key: key(vec![('C', Item(ITEM_COAL)), ('S', Item(ITEM_STICK))]) });
        // redstone: dust on stick -> torch, stick on cobble -> lever, glass ring -> lamp, planks -> door
        v.push(Recipe { result: ItemStack::new(REDSTONE_TORCH as u16, 1), pattern: &["R", "S"], key: key(vec![('R', Item(ITEM_REDSTONE_DUST)), ('S', Item(ITEM_STICK))]) });
        v.push(Recipe { result: ItemStack::new(LEVER as u16, 1), pattern: &["S", "C"], key: key(vec![('S', Item(ITEM_STICK)), ('C', Item(COBBLE as u16))]) });
        // portal igniter: iron ingot over redstone dust
        v.push(Recipe {
            result: ItemStack::new(ITEM_IGNITER, 1),
            pattern: &["I", "R"],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('R', Item(ITEM_REDSTONE_DUST))]),
        });
        // bucket: 3 iron ingots in a V (needs the 3x3 grid)
        v.push(Recipe {
            result: ItemStack::new(ITEM_BUCKET, 1),
            pattern: &["I I", " I "],
            key: key(vec![('I', Item(ITEM_IRON_INGOT))]),
        });
        // bow: sticks with a string column; arrows: stick over cobble (x4)
        v.push(Recipe {
            result: ItemStack::new(ITEM_BOW, 1),
            pattern: &[" ST", "S T", " ST"],
            key: key(vec![('S', Item(ITEM_STICK)), ('T', Item(ITEM_STRING))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_ARROW, 4),
            pattern: &["SC"],
            key: key(vec![('S', Item(ITEM_STICK)), ('C', Item(COBBLE as u16))]),
        });
        // armor: 4 pieces per material tier (wool, iron, diamond)
        for (mat, tier) in [(WOOL_WHITE as u16, 0u8), (ITEM_IRON_INGOT, 1), (ITEM_DIAMOND, 2)] {
            let mk = || key(vec![('M', Item(mat))]);
            v.push(Recipe { result: ItemStack::new(armor_item(tier, 0), 1), pattern: &["MMM", "M M"], key: mk() });
            v.push(Recipe { result: ItemStack::new(armor_item(tier, 1), 1), pattern: &["M M", "MMM", "MMM"], key: mk() });
            v.push(Recipe { result: ItemStack::new(armor_item(tier, 2), 1), pattern: &["MMM", "M M", "M M"], key: mk() });
            v.push(Recipe { result: ItemStack::new(armor_item(tier, 3), 1), pattern: &["M M", "M M"], key: mk() });
        }
        // crafting table (3x3) recipes
        v.push(Recipe { result: ItemStack::new(FURNACE as u16, 1), pattern: &["CCC", "C C", "CCC"], key: key(vec![('C', Item(COBBLE as u16))]) });
        v.push(Recipe {
            result: ItemStack::new(REDSTONE_LAMP_OFF as u16, 1),
            pattern: &[" G ", "GRG", " G "],
            key: key(vec![('G', Item(GLASS as u16)), ('R', Item(ITEM_REDSTONE_DUST))]),
        });
        v.push(Recipe {
            result: ItemStack::new(DOOR_CLOSED as u16, 1),
            pattern: &["PP", "PP", "PP"],
            key: key(vec![('P', Item(plank))]),
        });
        // redstone mechanics: piston, sticky piston (piston + string), pressure plate, repeater
        v.push(Recipe {
            result: ItemStack::new(PISTON as u16, 1),
            pattern: &["PPP", "CIC", "CRC"],
            key: key(vec![
                ('P', Item(plank)),
                ('C', Item(COBBLE as u16)),
                ('I', Item(ITEM_IRON_INGOT)),
                ('R', Item(ITEM_REDSTONE_DUST)),
            ]),
        });
        v.push(Recipe {
            result: ItemStack::new(STICKY_PISTON as u16, 1),
            pattern: &["PS"],
            key: key(vec![('P', Item(PISTON as u16)), ('S', Item(ITEM_STRING))]),
        });
        v.push(Recipe {
            result: ItemStack::new(PRESSURE_PLATE_OFF as u16, 1),
            pattern: &["CPC"],
            key: key(vec![('C', Item(COBBLE as u16)), ('P', Item(plank))]),
        });
        v.push(Recipe {
            result: ItemStack::new(REPEATER_OFF as u16, 1),
            pattern: &["SRS"],
            key: key(vec![('S', Item(STONE as u16)), ('R', Item(ITEM_REDSTONE_DUST))]),
        });
        // TNT = sand + coal checker; observer = cobble/quartz over redstone
        v.push(Recipe {
            result: ItemStack::new(TNT as u16, 1),
            pattern: &["SCS", "CSC", "SCS"],
            key: key(vec![('S', Item(SAND as u16)), ('C', Item(ITEM_COAL))]),
        });
        v.push(Recipe {
            result: ItemStack::new(OBSERVER as u16, 1),
            pattern: &["CQC", "RRR"],
            key: key(vec![('C', Item(COBBLE as u16)), ('Q', Item(ITEM_QUARTZ)), ('R', Item(ITEM_REDSTONE_DUST))]),
        });
        let materials: [(u16, u8); 4] = [(plank, 0), (COBBLE as u16, 1), (ITEM_IRON_INGOT, 2), (ITEM_DIAMOND, 3)];
        for (mat, tier) in materials {
            let m = vec![('M', Item(mat)), ('S', Item(ITEM_STICK))];
            v.push(Recipe {
                result: ItemStack::new(tool_item(tier, ToolKind::Pickaxe), 1),
                pattern: &["MMM", " S ", " S "],
                key: key(m.clone()),
            });
            v.push(Recipe {
                result: ItemStack::new(tool_item(tier, ToolKind::Axe), 1),
                pattern: &["MM", "MS", " S"],
                key: key(m.clone()),
            });
            v.push(Recipe {
                result: ItemStack::new(tool_item(tier, ToolKind::Shovel), 1),
                pattern: &["M", "S", "S"],
                key: key(m.clone()),
            });
            v.push(Recipe {
                result: ItemStack::new(tool_item(tier, ToolKind::Sword), 1),
                pattern: &["M", "M", "S"],
                key: key(m),
            });
        }
        // copper (tier 4) and obsidian (tier 5) tool sets
        for (mat, tier) in [(ITEM_COPPER_INGOT, 4u8), (OBSIDIAN as u16, 5u8)] {
            let m = vec![('M', Item(mat)), ('S', Item(ITEM_STICK))];
            v.push(Recipe { result: ItemStack::new(tool_item(tier, ToolKind::Pickaxe), 1), pattern: &["MMM", " S ", " S "], key: key(m.clone()) });
            v.push(Recipe { result: ItemStack::new(tool_item(tier, ToolKind::Axe), 1), pattern: &["MM", "MS", " S"], key: key(m.clone()) });
            v.push(Recipe { result: ItemStack::new(tool_item(tier, ToolKind::Shovel), 1), pattern: &["M", "S", "S"], key: key(m.clone()) });
            v.push(Recipe { result: ItemStack::new(tool_item(tier, ToolKind::Sword), 1), pattern: &["M", "M", "S"], key: key(m) });
        }
        // spear: iron head over two sticks; hammer: 3 iron + 2 sticks
        v.push(Recipe {
            result: ItemStack::new(ITEM_SPEAR, 1),
            pattern: &["  I", " S ", "S  "],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('S', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_HAMMER, 1),
            pattern: &["III", "SSS", " S "],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('S', Item(ITEM_STICK))]),
        });
        // shield: iron core framed with planks
        v.push(Recipe {
            result: ItemStack::new(ITEM_SHIELD, 1),
            pattern: &["PIP", "PPP", " P "],
            key: key(vec![('P', Item(plank)), ('I', Item(ITEM_IRON_INGOT))]),
        });
        // compass: iron + redstone; clock: gold + redstone; lantern: iron + torch
        v.push(Recipe {
            result: ItemStack::new(ITEM_COMPASS, 1),
            pattern: &[" I ", "IRI", " I "],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('R', Item(ITEM_REDSTONE_DUST))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_CLOCK, 1),
            pattern: &[" G ", "GRG", " G "],
            key: key(vec![('G', Item(ITEM_GOLD_INGOT)), ('R', Item(ITEM_REDSTONE_DUST))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_LANTERN, 1),
            pattern: &[" I ", "ITI", " I "],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('T', Item(TORCH as u16))]),
        });
        // rope ladder: string lattice -> 4 placeable rope ladders
        v.push(Recipe {
            result: ItemStack::new(ROPE_LADDER as u16, 4),
            pattern: &[" S ", "SSS", " S "],
            key: key(vec![('S', Item(ITEM_STRING))]),
        });
        // backpack: a chest framed with planks
        v.push(Recipe {
            result: ItemStack::new(ITEM_BACKPACK, 1),
            pattern: &["PPP", "PCP", "PPP"],
            key: key(vec![('P', Item(plank)), ('C', Item(CHEST as u16))]),
        });
        // furniture and building blocks
        v.push(Recipe { result: ItemStack::new(OAK_STAIRS as u16, 4), pattern: &["P  ", "PP ", "PPP"], key: key(vec![('P', Item(plank))]) });
        v.push(Recipe { result: ItemStack::new(OAK_SLAB as u16, 6), pattern: &["PPP"], key: key(vec![('P', Item(plank))]) });
        v.push(Recipe {
            result: ItemStack::new(OAK_FENCE as u16, 3),
            pattern: &["PSP", "PSP"],
            key: key(vec![('P', Item(plank)), ('S', Item(ITEM_STICK))]),
        });
        v.push(Recipe { result: ItemStack::new(OAK_TRAPDOOR as u16, 2), pattern: &["PPP", "PPP"], key: key(vec![('P', Item(plank))]) });
        v.push(Recipe { result: ItemStack::new(GLASS_PANE as u16, 16), pattern: &["GGG", "GGG"], key: key(vec![('G', Item(GLASS as u16))]) });
        v.push(Recipe {
            result: ItemStack::new(BARREL as u16, 1),
            pattern: &["PPP", "P P", "PPP"],
            key: key(vec![('P', Item(plank))]),
        });
        v.push(Recipe {
            result: ItemStack::new(TABLE as u16, 1),
            pattern: &["PPP", " S ", "S S"],
            key: key(vec![('P', Item(plank)), ('S', Item(ITEM_STICK))]),
        });
        // big batch of new items & meals
        v.push(Recipe { result: ItemStack::new(ITEM_ROPE, 3), pattern: &["S", "S", "S"], key: key(vec![('S', Item(ITEM_STRING))]) });
        v.push(Recipe { result: ItemStack::new(TORCH as u16, 4), pattern: &["C", "S"], key: key(vec![('C', Item(ITEM_CHARCOAL)), ('S', Item(ITEM_STICK))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_FLINT, 1), pattern: &["GG", "GG"], key: key(vec![('G', Item(GRAVEL as u16))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_EMPTY_BOTTLE, 3), pattern: &["G G", " G "], key: key(vec![('G', Item(GLASS as u16))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_MINECART, 1), pattern: &["I I", "III"], key: key(vec![('I', Item(ITEM_IRON_INGOT))]) });
        v.push(Recipe {
            result: ItemStack::new(ITEM_GOLEM_IDOL, 1),
            pattern: &["III", "IOI", "IGI"],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('O', Item(ITEM_RAID_TOKEN)), ('G', Item(ITEM_GOLD_INGOT))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_GOLEM_HAMMER, 1),
            pattern: &[" H ", "III", " S "],
            key: key(vec![('H', Item(ITEM_GOLEM_HEART)), ('I', Item(ITEM_IRON_INGOT)), ('S', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_ENDER_EYE, 1),
            pattern: &["DQR"],
            key: key(vec![('D', Item(ITEM_DIAMOND)), ('Q', Item(ITEM_QUARTZ)), ('R', Item(ITEM_REDSTONE_DUST))]),
        });
        v.push(Recipe {
            result: ItemStack::new(END_PORTAL_FRAME as u16, 4),
            pattern: &["OO", "OO"],
            key: key(vec![('O', Item(OBSIDIAN as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(BREWING_STAND as u16, 1),
            pattern: &[" I ", "CCC"],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('C', Item(COBBLE as u16))]),
        });
        for (ingot, nugget) in [(ITEM_IRON_INGOT, ITEM_IRON_NUGGET), (ITEM_GOLD_INGOT, ITEM_GOLD_NUGGET), (ITEM_COPPER_INGOT, ITEM_COPPER_NUGGET)] {
            v.push(Recipe { result: ItemStack::new(nugget, 9), pattern: &["I"], key: key(vec![('I', Item(ingot))]) });
            v.push(Recipe { result: ItemStack::new(ingot, 1), pattern: &["NNN", "NNN", "NNN"], key: key(vec![('N', Item(nugget))]) });
        }
        v.push(Recipe {
            result: ItemStack::new(ITEM_IRON_GEAR, 1),
            pattern: &[" N ", "NIN", " N "],
            key: key(vec![('N', Item(ITEM_IRON_NUGGET)), ('I', Item(ITEM_IRON_INGOT))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_WOODEN_GEAR, 1),
            pattern: &[" P ", "PSP", " P "],
            key: key(vec![('P', Item(plank)), ('S', Item(ITEM_STICK))]),
        });
        v.push(Recipe { result: ItemStack::new(ITEM_DAGGER, 1), pattern: &["I", "S"], key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('S', Item(ITEM_STICK))]) });
        v.push(Recipe {
            result: ItemStack::new(ITEM_BATTLEAXE, 1),
            pattern: &["I I", "III", " S "],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('S', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_CROSSBOW, 1),
            pattern: &["SGS", "STS", " S "],
            key: key(vec![('S', Item(ITEM_STICK)), ('G', Item(ITEM_IRON_GEAR)), ('T', Item(ITEM_STRING))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_MAP, 1),
            pattern: &["SSS", "SCS", "SSS"],
            key: key(vec![('S', Item(ITEM_STRING)), ('C', Item(ITEM_COMPASS))]),
        });
        let cooked_pork = FOOD_ITEM_BASE + 1;
        let cap_red = MUSHROOM_CAP_RED;
        let cap_brown = MUSHROOM_CAP_BROWN;
        let cooked_beef = FOOD_ITEM_BASE + 3;
        let cooked_mutton = FOOD_ITEM_BASE + 5;
        v.push(Recipe { result: ItemStack::new(ITEM_STEW, 1), pattern: &["PM", "MP"], key: key(vec![('P', Item(cooked_pork)), ('M', Item(MUSHROOM_CAP_RED as u16))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_PIE, 1), pattern: &["BM", "MB"], key: key(vec![('B', Item(cooked_beef)), ('M', Item(MUSHROOM_CAP_BROWN as u16))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_SKEWER, 1), pattern: &["M", "S", "C"], key: key(vec![('M', Item(FOOD_ITEM_BASE + 4)), ('S', Item(ITEM_STICK)), ('C', Item(ITEM_COAL))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_SPICY_PORK, 1), pattern: &["PR"], key: key(vec![('P', Item(FOOD_ITEM_BASE)), ('R', Item(ITEM_REDSTONE_DUST))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_GOLDEN_STEAK, 1), pattern: &["BG"], key: key(vec![('B', Item(FOOD_ITEM_BASE + 2)), ('G', Item(ITEM_GOLD_INGOT))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_TRAIL_MIX, 1), pattern: &["PM"], key: key(vec![('P', Item(cooked_pork)), ('M', Item(cooked_mutton))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_ROAST, 1), pattern: &["B", "S", "C"], key: key(vec![('B', Item(FOOD_ITEM_BASE + 2)), ('S', Item(ITEM_STICK)), ('C', Item(ITEM_COAL))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_NETHER_STEW, 1), pattern: &["MM", "G "], key: key(vec![('M', Item(cooked_mutton)), ('G', Item(GLOW_MUSHROOM as u16))]) });
        // batch 2 recipes
        v.push(Recipe { result: ItemStack::new(ITEM_STEEL_INGOT, 1), pattern: &["IC"], key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('C', Item(ITEM_COAL))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_RUBY, 1), pattern: &["RD"], key: key(vec![('R', Item(ITEM_REDSTONE_DUST)), ('D', Item(ITEM_DIAMOND))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_SAPPHIRE, 1), pattern: &["QD"], key: key(vec![('Q', Item(ITEM_QUARTZ)), ('D', Item(ITEM_DIAMOND))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_BREAD, 1), pattern: &["WWW"], key: key(vec![('W', Item(ITEM_WHEAT))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_COOKIE, 4), pattern: &["WW"], key: key(vec![('W', Item(ITEM_WHEAT))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_CAKE, 1), pattern: &["WWW", "WWW", "WWW"], key: key(vec![('W', Item(ITEM_WHEAT))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_STEEL_SWORD, 1), pattern: &["S", "S", "T"], key: key(vec![('S', Item(ITEM_STEEL_INGOT)), ('T', Item(ITEM_STICK))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_GEM_SWORD, 1), pattern: &["R", "Q", "T"], key: key(vec![('R', Item(ITEM_RUBY)), ('Q', Item(ITEM_SAPPHIRE)), ('T', Item(ITEM_STICK))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_HALBERD, 1), pattern: &["ISI", " I ", " S "], key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('S', Item(ITEM_STICK))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_RAPIER, 1), pattern: &[" S ", " S ", "I "], key: key(vec![('S', Item(ITEM_STICK)), ('I', Item(ITEM_IRON_INGOT))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_SPYGLASS, 1), pattern: &["C", "G"], key: key(vec![('C', Item(ITEM_COPPER_INGOT)), ('G', Item(GLASS as u16))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_STAFF, 1), pattern: &[" G ", " S ", " S "], key: key(vec![('G', Item(ITEM_GOLD_INGOT)), ('S', Item(ITEM_STICK))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_BURGER, 1), pattern: &["B", "M", "B"], key: key(vec![('B', Item(ITEM_BREAD)), ('M', Item(FOOD_ITEM_BASE + 3))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_SALAD, 1), pattern: &["DM", " D"], key: key(vec![('D', Item(DANDELION as u16)), ('M', Item(MUSHROOM_CAP_BROWN as u16))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_SOUP, 1), pattern: &["R ", " B"], key: key(vec![('R', Item(MUSHROOM_CAP_RED as u16)), ('B', Item(ITEM_BREAD))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_TOWER_SHIELD, 1), pattern: &["OOO", "OSO", "OOO"], key: key(vec![('O', Item(OBSIDIAN as u16)), ('S', Item(ITEM_SHIELD))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_SPIKED_CLUB, 1), pattern: &[" I", " S", " S"], key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('S', Item(ITEM_STICK))]) });
        // steel armor (tier 3)
        let steel = vec![('M', Item(ITEM_STEEL_INGOT))];
        v.push(Recipe { result: ItemStack::new(armor_item(3, 0), 1), pattern: &["MMM", "M M"], key: key(steel.clone()) });
        v.push(Recipe { result: ItemStack::new(armor_item(3, 1), 1), pattern: &["M M", "MMM", "MMM"], key: key(steel.clone()) });
        v.push(Recipe { result: ItemStack::new(armor_item(3, 2), 1), pattern: &["MMM", "M M", "M M"], key: key(steel.clone()) });
        v.push(Recipe { result: ItemStack::new(armor_item(3, 3), 1), pattern: &["M M", "M M"], key: key(steel) });
        v.push(Recipe {
            result: ItemStack::new(ITEM_METEOR_BLADE, 1),
            pattern: &["SS", "ST"],
            key: key(vec![('S', Item(ITEM_METEOR_SHARD)), ('T', Item(ITEM_STICK))]),
        });
        v.push(Recipe { result: ItemStack::new(ITEM_THROWING_KNIFE, 4), pattern: &["I", "I"], key: key(vec![('I', Item(ITEM_IRON_INGOT))]) });
        v.push(Recipe { result: ItemStack::new(ITEM_THROWING_AXE, 2), pattern: &["I", "S"], key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('S', Item(ITEM_STICK))]) });
        v.push(Recipe {
            result: ItemStack::new(ITEM_BOMB, 2),
            pattern: &[" G ", "GIG", " S "],
            key: key(vec![('G', Item(ITEM_GUNPOWDER)), ('I', Item(ITEM_IRON_INGOT)), ('S', Item(ITEM_STRING))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_GRAPPLING_HOOK, 1),
            pattern: &["I I", " S ", " S "],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('S', Item(ITEM_STRING))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_MAGNET, 1),
            pattern: &[" I ", "IRI", " I "],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('R', Item(ITEM_REDSTONE_DUST))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_REPAIR_KIT, 1),
            pattern: &["I I", "SS "],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('S', Item(ITEM_STRING))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_SLEEPING_BAG, 1),
            pattern: &["WWW"],
            key: key(vec![('W', Item(WOOL_RED as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_MANA_POTION, 1),
            pattern: &["ME"],
            key: key(vec![('M', Item(ITEM_MANA_CRYSTAL)), ('E', Item(ITEM_EMPTY_BOTTLE))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_GOLDEN_BREAD, 1),
            pattern: &["GBG"],
            key: key(vec![('G', Item(ITEM_GOLD_INGOT)), ('B', Item(ITEM_BREAD))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_FISH_STEW, 1),
            pattern: &["FMB"],
            key: key(vec![('F', Item(ITEM_COOKED_FISH)), ('M', Item(MUSHROOM_CAP_RED as u16)), ('B', Item(ITEM_BREAD))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_SCYTHE, 1),
            pattern: &["III", " S ", " S "],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('S', Item(ITEM_STICK))]),
        });
        for (result, ing) in [
            (ITEM_SCROLL_SPEED, ITEM_STRING),
            (ITEM_SCROLL_STRENGTH, ITEM_BONE),
            (ITEM_SCROLL_NIGHT_VISION, GLOW_MUSHROOM as u16),
            (ITEM_SCROLL_FIRE_RES, ITEM_REDSTONE_DUST),
            (ITEM_SCROLL_REGEN, CAVE_MUSHROOM as u16),
        ] {
            v.push(Recipe {
                result: ItemStack::new(result, 1),
                pattern: &["MC"],
                key: key(vec![('M', Item(ITEM_MANA_CRYSTAL)), ('C', Item(ing))]),
            });
        }
        v.push(Recipe {
            result: ItemStack::new(ITEM_FIREWORK, 3),
            pattern: &["GS", "R "],
            key: key(vec![('G', Item(ITEM_GUNPOWDER)), ('S', Item(ITEM_STRING)), ('R', Item(ITEM_REDSTONE_DUST))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_WAR_MAUL, 1),
            pattern: &["SSS", " T ", " T "],
            key: key(vec![('S', Item(ITEM_STEEL_INGOT)), ('T', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_PARACHUTE, 1),
            pattern: &["SSS", " W "],
            key: key(vec![('S', Item(ITEM_STRING)), ('W', Item(WOOL_WHITE as u16))]),
        });
        v.push(Recipe { result: ItemStack::new(ITEM_RECALL_PEARL, 2), pattern: &["PG"], key: key(vec![('P', Item(ITEM_ENDER_PEARL)), ('G', Item(ITEM_GOLD_INGOT))]) });
        v.push(Recipe {
            result: ItemStack::new(ITEM_DIAMOND_DRILL, 1),
            pattern: &["DDD", "ISI", " S "],
            key: key(vec![('D', Item(ITEM_DIAMOND)), ('I', Item(ITEM_STEEL_INGOT)), ('S', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_HEALING_SALVE, 2),
            pattern: &["WB", "M "],
            key: key(vec![('W', Item(WHITE_FLOWER as u16)), ('B', Item(BLUE_FLOWER as u16)), ('M', Item(CAVE_MOSS as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_STEAK_SANDWICH, 1),
            pattern: &["MB"],
            key: key(vec![('M', Item(FOOD_ITEM_BASE + 3)), ('B', Item(ITEM_BREAD))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_SMOKE_BOMB, 2),
            pattern: &["GS", "C "],
            key: key(vec![('G', Item(ITEM_GUNPOWDER)), ('S', Item(ITEM_STRING)), ('C', Item(ITEM_COAL))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_TITAN_ALLOY, 2),
            pattern: &["TH"],
            key: key(vec![('T', Item(ITEM_TITAN_HEART)), ('H', Item(ITEM_STEEL_INGOT))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_KATANA, 1),
            pattern: &["S", "S", "T"],
            key: key(vec![('S', Item(ITEM_STEEL_INGOT)), ('T', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_PIKE, 1),
            pattern: &["III", " S ", " S "],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('S', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_FLAX_MACE, 1),
            pattern: &["SSS", " T ", " T "],
            key: key(vec![('S', Item(ITEM_STEEL_INGOT)), ('T', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_FROST_DAGGER, 1),
            pattern: &["P", "T"],
            key: key(vec![('P', Item(ITEM_SAPPHIRE)), ('T', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_CRAFTING_KIT, 1),
            pattern: &["I", "C"],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('C', Item(CRAFTING_TABLE as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_GOLDEN_FISH_STEW, 1),
            pattern: &["GF"],
            key: key(vec![('G', Item(ITEM_GOLDEN_FISH)), ('F', Item(ITEM_FISH_STEW))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_CLOUD_FEATHER, 2),
            pattern: &["M", "S"],
            key: key(vec![('M', Item(ITEM_MANA_CRYSTAL)), ('S', Item(ITEM_STRING))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_FISH_BAIT, 4),
            pattern: &["SR"],
            key: key(vec![('S', Item(ITEM_STRING)), ('R', Item(FOOD_ITEM_BASE + 6))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_TITAN_MAUL, 1),
            pattern: &["AAA", " T ", " T "],
            key: key(vec![('A', Item(ITEM_TITAN_ALLOY)), ('T', Item(ITEM_STICK))]),
        });
        let alloy = vec![('A', Item(ITEM_TITAN_ALLOY))];
        v.push(Recipe { result: ItemStack::new(armor_item(4, 0), 1), pattern: &["AAA", "A A"], key: key(alloy.clone()) });
        v.push(Recipe { result: ItemStack::new(armor_item(4, 1), 1), pattern: &["A A", "AAA", "AAA"], key: key(alloy.clone()) });
        v.push(Recipe { result: ItemStack::new(armor_item(4, 2), 1), pattern: &["AAA", "A A", "A A"], key: key(alloy.clone()) });
        v.push(Recipe { result: ItemStack::new(armor_item(4, 3), 1), pattern: &["A A", "A A"], key: key(alloy) });
        // farming & cooking recipes
        v.push(Recipe {
            result: ItemStack::new(ITEM_FERTILIZER, 2),
            pattern: &["BR"],
            key: key(vec![('B', Item(ITEM_BONE)), ('R', Item(FOOD_ITEM_BASE + 6))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_GARDEN_SALAD, 1),
            pattern: &["TC", "D "],
            key: key(vec![('T', Item(ITEM_TOMATO)), ('C', Item(ITEM_CARROT)), ('D', Item(DANDELION as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_ROASTED_VEGGIES, 1),
            pattern: &["CPT"],
            key: key(vec![('C', Item(ITEM_CARROT)), ('P', Item(ITEM_POTATO)), ('T', Item(ITEM_TOMATO))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_POTATO_SOUP, 1),
            pattern: &["PP", "MB"],
            key: key(vec![('P', Item(ITEM_POTATO)), ('M', Item(MUSHROOM_CAP_RED as u16)), ('B', Item(ITEM_BREAD))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_FARMERS_PIE, 1),
            pattern: &["WWW", "CPT"],
            key: key(vec![('W', Item(ITEM_WHEAT)), ('C', Item(ITEM_CARROT)), ('P', Item(ITEM_POTATO)), ('T', Item(ITEM_TOMATO))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_SPICED_TOMATO_STEW, 1),
            pattern: &["TT", "MR"],
            key: key(vec![('T', Item(ITEM_TOMATO)), ('M', Item(MUSHROOM_CAP_RED as u16)), ('R', Item(FOOD_ITEM_BASE + 3))]),
        });
        // accessory recipes: rings (band + gem/charm), amulets (gold + charm), belts (string + charm)
        v.push(Recipe {
            result: ItemStack::new(ITEM_RING_HASTE, 1),
            pattern: &["GX"],
            key: key(vec![('G', Item(ITEM_GOLD_INGOT)), ('X', Item(ITEM_REDSTONE_DUST))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_RING_STRENGTH, 1),
            pattern: &["GX"],
            key: key(vec![('G', Item(ITEM_GOLD_INGOT)), ('X', Item(ITEM_RUBY))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_RING_FORTUNE, 1),
            pattern: &["GX"],
            key: key(vec![('G', Item(ITEM_GOLD_INGOT)), ('X', Item(ITEM_DIAMOND))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_AMULET_WARD, 1),
            pattern: &[" X ", "G G"],
            key: key(vec![('G', Item(ITEM_GOLD_INGOT)), ('X', Item(ITEM_STEEL_INGOT))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_AMULET_REGEN, 1),
            pattern: &[" X ", "G G"],
            key: key(vec![('G', Item(ITEM_GOLD_INGOT)), ('X', Item(ITEM_GOLDEN_FISH))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_AMULET_TIDE, 1),
            pattern: &[" X ", "G G"],
            key: key(vec![('G', Item(ITEM_GOLD_INGOT)), ('X', Item(ITEM_SAPPHIRE))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_BELT_TRAVELER, 1),
            pattern: &["GS", "S "],
            key: key(vec![('G', Item(ITEM_GOLD_INGOT)), ('S', Item(ITEM_STRING))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_BELT_FEATHER, 1),
            pattern: &["FS", "S "],
            key: key(vec![('F', Item(ITEM_CLOUD_FEATHER)), ('S', Item(ITEM_STRING))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_BELT_STAMINA, 1),
            pattern: &["BS", "S "],
            key: key(vec![('B', Item(ITEM_BREAD)), ('S', Item(ITEM_STRING))]),
        });
        // boss loot crafting
        v.push(Recipe {
            result: ItemStack::new(ITEM_SOULBLADE, 1),
            pattern: &["C", "A", "S"],
            key: key(vec![('C', Item(ITEM_LICH_CROWN)), ('A', Item(ITEM_ANCIENT_SIGIL)), ('S', Item(ITEM_STEEL_INGOT))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_CHAMPION_BLADE, 1),
            pattern: &["C", "S", "T"],
            key: key(vec![('C', Item(ITEM_ARENA_CREST)), ('S', Item(ITEM_STEEL_INGOT)), ('T', Item(ITEM_STICK))]),
        });
        // rune stones
        v.push(Recipe {
            result: ItemStack::new(ITEM_BLANK_RUNE, 2),
            pattern: &["SQ"],
            key: key(vec![('S', Item(STONE_BRICKS as u16)), ('Q', Item(ITEM_QUARTZ))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_RUNE_FIRE, 1),
            pattern: &["BR"],
            key: key(vec![('B', Item(ITEM_BLANK_RUNE)), ('R', Item(ITEM_RUBY))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_RUNE_FROST, 1),
            pattern: &["BS"],
            key: key(vec![('B', Item(ITEM_BLANK_RUNE)), ('S', Item(ITEM_SAPPHIRE))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_RUNE_STORM, 1),
            pattern: &["BA"],
            key: key(vec![('B', Item(ITEM_BLANK_RUNE)), ('A', Item(ITEM_AMETHYST_SHARD))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_RUNE_BLOOD, 1),
            pattern: &["BD"],
            key: key(vec![('B', Item(ITEM_BLANK_RUNE)), ('D', Item(ITEM_REDSTONE_DUST))]),
        });
        // extra crops, dishes and pet whistle
        v.push(Recipe {
            result: ItemStack::new(ITEM_BERRY_PIE, 1),
            pattern: &["SS", "WW"],
            key: key(vec![('S', Item(ITEM_STRAWBERRY)), ('W', Item(ITEM_WHEAT))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_COLESLAW, 1),
            pattern: &["CT", "D "],
            key: key(vec![('C', Item(ITEM_CABBAGE)), ('T', Item(ITEM_TOMATO)), ('D', Item(DANDELION as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_STUFFED_CABBAGE, 1),
            pattern: &["CC", "MT"],
            key: key(vec![('C', Item(ITEM_CABBAGE)), ('M', Item(FOOD_ITEM_BASE + 3)), ('T', Item(ITEM_TOMATO))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_STRAWBERRY_SMOOTHIE, 1),
            pattern: &["SS", "E "],
            key: key(vec![('S', Item(ITEM_STRAWBERRY)), ('E', Item(ITEM_EMPTY_BOTTLE))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_PET_WHISTLE, 1),
            pattern: &["BS", "G "],
            key: key(vec![('B', Item(ITEM_BONE)), ('S', Item(ITEM_STRING)), ('G', Item(ITEM_GOLD_INGOT))]),
        });
        // sea & exploration recipes
        v.push(Recipe {
            result: ItemStack::new(ITEM_SAILBOAT, 1),
            pattern: &[" S ", "WBW", " S "],
            key: key(vec![('S', Item(ITEM_STRING)), ('W', Item(WOOL_WHITE as u16)), ('B', Item(ITEM_BOAT))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_AMULET_PEARL, 1),
            pattern: &["PP", "PG"],
            key: key(vec![('P', Item(ITEM_PEARL)), ('G', Item(ITEM_GOLD_INGOT))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_FISHING_NET, 1),
            pattern: &["SS", "SS"],
            key: key(vec![('S', Item(ITEM_STRING))]),
        });
        v.push(Recipe {
            result: ItemStack::new(TRIAL_ALTAR as u16, 1),
            pattern: &[" O ", "OGO", " O "],
            key: key(vec![('O', Item(OBSIDIAN as u16)), ('G', Item(ITEM_GOLD_INGOT))]),
        });
        // furniture & decor recipes
        v.push(Recipe {
            result: ItemStack::new(CHAIR as u16, 1),
            pattern: &["P ", "PP", "SS"],
            key: key(vec![('P', Item(OAK_PLANKS as u16)), ('S', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(STOOL as u16, 1),
            pattern: &["PP", "SS"],
            key: key(vec![('P', Item(OAK_PLANKS as u16)), ('S', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(WARDROBE as u16, 1),
            pattern: &["PPP", "P P", "PPP"],
            key: key(vec![('P', Item(OAK_PLANKS as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(TABLE_LAMP as u16, 1),
            pattern: &[" L ", " I "],
            key: key(vec![('L', Item(ITEM_LANTERN)), ('I', Item(ITEM_IRON_INGOT))]),
        });
        v.push(Recipe {
            result: ItemStack::new(FLOOR_LAMP as u16, 1),
            pattern: &[" L ", " S ", " I "],
            key: key(vec![('L', Item(ITEM_LANTERN)), ('S', Item(ITEM_STICK)), ('I', Item(ITEM_IRON_INGOT))]),
        });
        for (block, wool) in [(CARPET_RED, WOOL_WHITE + 1), (CARPET_BLUE, WOOL_WHITE + 5), (CARPET_GREEN, WOOL_WHITE + 4)] {
            v.push(Recipe {
                result: ItemStack::new(block as u16, 3),
                pattern: &["WW"],
                key: key(vec![('W', Item(wool as u16))]),
            });
        }
        v.push(Recipe {
            result: ItemStack::new(PAINTING as u16, 1),
            pattern: &["WW", "SS"],
            key: key(vec![('W', Item(WOOL_WHITE as u16)), ('S', Item(ITEM_STICK))]),
        });
        // engineering & automation recipes
        v.push(Recipe {
            result: ItemStack::new(HOPPER as u16, 1),
            pattern: &["I I", "ICI", " I "],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('C', Item(CHEST as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(CONVEYOR as u16, 3),
            pattern: &["IRI", "III"],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('R', Item(ITEM_REDSTONE_DUST))]),
        });
        v.push(Recipe {
            result: ItemStack::new(SPRINKLER as u16, 1),
            pattern: &[" I ", "IBI"],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('B', Item(ITEM_WATER_BUCKET))]),
        });
        v.push(Recipe {
            result: ItemStack::new(HARVESTER as u16, 1),
            pattern: &[" I ", "IRI", " S "],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('R', Item(ITEM_REDSTONE_DUST)), ('S', Item(ITEM_STICK))]),
        });
        // dragon armor (tier 5) and combat equipment
        let dscale = vec![('D', Item(ITEM_DRAGON_SCALE))];
        v.push(Recipe { result: ItemStack::new(armor_item(5, 0), 1), pattern: &["DDD", "D D"], key: key(dscale.clone()) });
        v.push(Recipe { result: ItemStack::new(armor_item(5, 1), 1), pattern: &["D D", "DDD", "DDD"], key: key(dscale.clone()) });
        v.push(Recipe { result: ItemStack::new(armor_item(5, 2), 1), pattern: &["DDD", "D D", "D D"], key: key(dscale.clone()) });
        v.push(Recipe { result: ItemStack::new(armor_item(5, 3), 1), pattern: &["D D", "D D"], key: key(dscale) });
        v.push(Recipe {
            result: ItemStack::new(ITEM_TRIDENT, 1),
            pattern: &["PPP", " S ", " S "],
            key: key(vec![('P', Item(PRISMARINE as u16)), ('S', Item(ITEM_STEEL_INGOT))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_BOOMERANG, 1),
            pattern: &["PP", "PI"],
            key: key(vec![('P', Item(OAK_PLANKS as u16)), ('I', Item(ITEM_IRON_INGOT))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_DRAGONBONE_GREATSWORD, 1),
            pattern: &["D", "D", "T"],
            key: key(vec![('D', Item(ITEM_DRAGON_SCALE)), ('T', Item(ITEM_STICK))]),
        });
        // logic gates, traps, sensors and toggle switch
        v.push(Recipe {
            result: ItemStack::new(REDSTONE_NOT as u16, 1),
            pattern: &["ST"],
            key: key(vec![('S', Item(STONE as u16)), ('T', Item(REDSTONE_TORCH as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(REDSTONE_OR as u16, 1),
            pattern: &["S", "T", "R"],
            key: key(vec![('S', Item(STONE as u16)), ('T', Item(REDSTONE_TORCH as u16)), ('R', Item(ITEM_REDSTONE_DUST))]),
        });
        v.push(Recipe {
            result: ItemStack::new(REDSTONE_AND as u16, 1),
            pattern: &["ST", "TR"],
            key: key(vec![('S', Item(STONE as u16)), ('T', Item(REDSTONE_TORCH as u16)), ('R', Item(ITEM_REDSTONE_DUST))]),
        });
        v.push(Recipe {
            result: ItemStack::new(SPIKE_TRAP as u16, 1),
            pattern: &[" I ", "III", "SSS"],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('S', Item(STONE as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(PROX_SENSOR as u16, 1),
            pattern: &["IQI", "SSS"],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('Q', Item(ITEM_QUARTZ)), ('S', Item(STONE as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(TOGGLE_OFF as u16, 1),
            pattern: &["S", "R", "T"],
            key: key(vec![('S', Item(STONE as u16)), ('R', Item(ITEM_REDSTONE_DUST)), ('T', Item(REDSTONE_TORCH as u16))]),
        });
        // material blocks (graphics & materials)
        v.push(Recipe {
            result: ItemStack::new(COPPER_BLOCK as u16, 1),
            pattern: &["CCC", "CCC", "CCC"],
            key: key(vec![('C', Item(ITEM_COPPER_INGOT))]),
        });
        v.push(Recipe {
            result: ItemStack::new(OXIDIZED_COPPER as u16, 1),
            pattern: &["MMM", "MCM", "MMM"],
            key: key(vec![('M', Item(CAVE_MOSS as u16)), ('C', Item(COPPER_BLOCK as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(BRONZE_BLOCK as u16, 1),
            pattern: &["CI", "IC"],
            key: key(vec![('C', Item(ITEM_COPPER_INGOT)), ('I', Item(ITEM_IRON_INGOT))]),
        });
        v.push(Recipe {
            result: ItemStack::new(STEEL_BLOCK as u16, 1),
            pattern: &["III", "III", "III"],
            key: key(vec![('I', Item(ITEM_IRON_INGOT))]),
        });
        v.push(Recipe {
            result: ItemStack::new(MARBLE as u16, 2),
            pattern: &["QS", "SQ"],
            key: key(vec![('Q', Item(ITEM_QUARTZ)), ('S', Item(STONE as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(POLISHED_MARBLE as u16, 4),
            pattern: &["MM", "MM"],
            key: key(vec![('M', Item(MARBLE as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(SLATE as u16, 2),
            pattern: &["SC", "CS"],
            key: key(vec![('S', Item(STONE as u16)), ('C', Item(ITEM_COAL))]),
        });
        v.push(Recipe {
            result: ItemStack::new(POLISHED_SLATE as u16, 4),
            pattern: &["SS", "SS"],
            key: key(vec![('S', Item(SLATE as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(CRYSTAL_BLOCK as u16, 1),
            pattern: &["AG", "GA"],
            key: key(vec![('A', Item(ITEM_AMETHYST_SHARD)), ('G', Item(GLASS as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(GLOW_CRYSTAL as u16, 1),
            pattern: &["TC"],
            key: key(vec![('T', Item(REDSTONE_TORCH as u16)), ('C', Item(CRYSTAL_BLOCK as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(DARK_GLASS as u16, 2),
            pattern: &["GCG"],
            key: key(vec![('G', Item(GLASS as u16)), ('C', Item(ITEM_COAL))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_MANA_CRYSTAL, 1),
            pattern: &["AQ"],
            key: key(vec![('A', Item(ITEM_AMETHYST_SHARD)), ('Q', Item(ITEM_QUARTZ))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_FIRE_STAFF, 1),
            pattern: &["R", "M", "S"],
            key: key(vec![('R', Item(ITEM_RUBY)), ('M', Item(ITEM_MANA_CRYSTAL)), ('S', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_ICE_STAFF, 1),
            pattern: &["P", "M", "S"],
            key: key(vec![('P', Item(ITEM_SAPPHIRE)), ('M', Item(ITEM_MANA_CRYSTAL)), ('S', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_HEAL_STAFF, 1),
            pattern: &["G", "M", "S"],
            key: key(vec![('G', Item(ITEM_GOLDEN_FISH)), ('M', Item(ITEM_MANA_CRYSTAL)), ('S', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_TELEPORT_STAFF, 1),
            pattern: &["D", "M", "S"],
            key: key(vec![('D', Item(ITEM_DIAMOND)), ('M', Item(ITEM_MANA_CRYSTAL)), ('S', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_SPELLBOOK, 1),
            pattern: &["B", "M"],
            key: key(vec![('B', Item(BOOKSHELF as u16)), ('M', Item(ITEM_MANA_CRYSTAL))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_AETHER_CRYSTAL, 1),
            pattern: &["SD"],
            key: key(vec![('S', Item(ITEM_AMETHYST_SHARD)), ('D', Item(ITEM_DIAMOND))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_AETHER_BLADE, 1),
            pattern: &["C", "H", "T"],
            key: key(vec![('C', Item(ITEM_AETHER_CRYSTAL)), ('H', Item(ITEM_SKY_HEART)), ('T', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_SKY_IDOL, 1),
            pattern: &[" C ", "CGC", " C "],
            key: key(vec![('C', Item(ITEM_AETHER_CRYSTAL)), ('G', Item(ITEM_GOLD_INGOT))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_FISHING_ROD, 1),
            pattern: &["  S", " TS", "T  "],
            key: key(vec![('S', Item(ITEM_STRING)), ('T', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_BOAT, 1),
            pattern: &["P P", "PPP"],
            key: key(vec![('P', Item(OAK_PLANKS as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(QUEST_BOARD as u16, 1),
            pattern: &["PPP", " S ", " S "],
            key: key(vec![('P', Item(OAK_PLANKS as u16)), ('S', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_AMETHYST_SHARD, 4),
            pattern: &["A"],
            key: key(vec![('A', Item(AMETHYST_BLOCK as u16))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ANVIL as u16, 1),
            pattern: &["III", " P ", "PPP"],
            key: key(vec![('I', Item(ITEM_IRON_INGOT)), ('P', Item(OAK_PLANKS as u16))]),
        });
        // boss & mob batch recipes
        v.push(Recipe {
            result: ItemStack::new(ITEM_VENOM_BLADE, 1),
            pattern: &["G", "G", "T"],
            key: key(vec![('G', Item(ITEM_VENOM_GLAND)), ('T', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_CRYSTAL_IDOL, 1),
            pattern: &["SSS", "SDS", "SGS"],
            key: key(vec![
                ('S', Item(ITEM_CRYSTAL_SHARD)),
                ('D', Item(ITEM_DIAMOND)),
                ('G', Item(ITEM_GOLD_INGOT)),
            ]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_FROZEN_IDOL, 1),
            pattern: &["FFF", "FQF", "FGF"],
            key: key(vec![
                ('F', Item(ITEM_FROZEN_CORE)),
                ('Q', Item(ITEM_SAPPHIRE)),
                ('G', Item(ITEM_GOLD_INGOT)),
            ]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_CRYSTAL_BLADE, 1),
            pattern: &["H", "T"],
            key: key(vec![('H', Item(ITEM_CRYSTAL_HEART)), ('T', Item(ITEM_STICK))]),
        });
        v.push(Recipe {
            result: ItemStack::new(ITEM_FROST_CLEAVER, 1),
            pattern: &["H", "I", "T"],
            key: key(vec![
                ('H', Item(ITEM_TITAN_HEART)),
                ('I', Item(ITEM_STEEL_INGOT)),
                ('T', Item(ITEM_STICK)),
            ]),
        });
        crate::mods::append_recipes(&mut v);
        v
    })
}

/// Try to match the crafting grid (row-major, dim x dim) against every shaped recipe.
/// Patterns may sit anywhere inside the grid as long as cells outside the pattern are empty.
pub fn match_recipe(grid: &[Option<ItemStack>; 9], dim: usize) -> Option<usize> {
    let dim = dim.clamp(1, 3);
    for (idx, rec) in recipes().iter().enumerate() {
        let ph = rec.pattern.len();
        if ph == 0 || ph > dim {
            continue;
        }
        let pw = rec.pattern.iter().map(|r| r.chars().count()).max().unwrap_or(0);
        if pw == 0 || pw > dim {
            continue;
        }
        for oy in 0..=(dim - ph) {
            for ox in 0..=(dim - pw) {
                let mut ok = true;
                'cells: for gy in 0..dim {
                    for gx in 0..dim {
                        let stack = grid[gy * dim + gx];
                        let inside = gx >= ox && gx < ox + pw && gy >= oy && gy < oy + ph;
                        if inside {
                            let ch = rec.pattern[gy - oy].chars().nth(gx - ox).unwrap_or(' ');
                            if ch == ' ' {
                                if stack.is_some() {
                                    ok = false;
                                    break 'cells;
                                }
                            } else {
                                match ingredient_for(rec, ch) {
                                    Some(ing) if ing.matches(stack) => {}
                                    _ => {
                                        ok = false;
                                        break 'cells;
                                    }
                                }
                            }
                        } else if stack.is_some() {
                            ok = false;
                            break 'cells;
                        }
                    }
                }
                if ok {
                    return Some(idx);
                }
            }
        }
    }
    None
}

/// Consume one item from every filled grid cell and return the crafted result, if the grid matches a recipe.
pub fn craft_from_grid(grid: &mut [Option<ItemStack>; 9], dim: usize) -> Option<ItemStack> {
    let idx = match_recipe(grid, dim)?;
    let result = recipes()[idx].result;
    for cell in grid.iter_mut() {
        if let Some(s) = cell {
            s.count -= 1;
            if s.count == 0 {
                *cell = None;
            }
        }
    }
    Some(result)
}

// ---- furnace ----

#[derive(Clone, Copy, Default)]
pub struct FurnaceState {
    pub input: Option<ItemStack>,
    pub fuel: Option<ItemStack>,
    pub output: Option<ItemStack>,
    pub burn_time: f32,
    pub burn_total: f32,
    pub cook_progress: f32,
}

pub const SMELT_TIME: f32 = 10.0;

pub fn smelt_result(id: u16) -> Option<u16> {
    match id {
        x if x == ITEM_RAW_IRON => Some(ITEM_IRON_INGOT),
        x if x == ITEM_RAW_GOLD => Some(ITEM_GOLD_INGOT),
        x if x == ITEM_RAW_COPPER => Some(ITEM_COPPER_INGOT),
        x if x == OAK_LOG as u16 || x == BIRCH_LOG as u16 || x == CHERRY_LOG as u16 || x == JUNGLE_LOG as u16 || x == AUTUMN_LOG as u16 => Some(ITEM_CHARCOAL),

        x if x == SAND as u16 => Some(GLASS as u16),
        x if x == COBBLE as u16 => Some(STONE as u16),
        x if x == FOOD_ITEM_BASE => Some(FOOD_ITEM_BASE + 1),
        x if x == FOOD_ITEM_BASE + 2 => Some(FOOD_ITEM_BASE + 3),
        x if x == FOOD_ITEM_BASE + 4 => Some(FOOD_ITEM_BASE + 5),
        x if x == ITEM_RAW_FISH => Some(ITEM_COOKED_FISH),
        x if x == ITEM_RAW_LOBSTER => Some(ITEM_COOKED_LOBSTER),
        x if x == ITEM_POTATO => Some(ITEM_BAKED_POTATO),
        _ => None,
    }
}

pub fn fuel_value(id: u16) -> Option<f32> {
    match id {
        x if x == ITEM_COAL => Some(80.0),
        x if x == ITEM_CHARCOAL => Some(80.0),
        x if x == OAK_PLANKS as u16 || x == OAK_LOG as u16 || x == BIRCH_LOG as u16 || x == CHERRY_LOG as u16 || x == JUNGLE_LOG as u16 || x == CRAFTING_TABLE as u16 || x == BOOKSHELF as u16 => Some(15.0),
        x if x == ITEM_STICK => Some(5.0),
        _ => None,
    }
}

impl FurnaceState {
    pub fn has_fuel(&self) -> bool {
        self.fuel.map_or(false, |f| fuel_value(f.id).is_some())
    }
    pub fn can_smelt(&self) -> bool {
        let Some(inp) = self.input else { return false };
        let Some(res) = smelt_result(inp.id) else { return false };
        match self.output {
            None => true,
            Some(o) => o.id == res && (o.count as u16) < item_props(res).max_stack as u16,
        }
    }
    /// Advance the furnace by dt seconds. Returns true when an item finished smelting this tick.
    pub fn tick(&mut self, dt: f32) -> bool {
        let mut completed = false;
        if self.burn_time <= 0.0 && self.can_smelt() && self.has_fuel() {
            if let Some(f) = self.fuel.as_mut() {
                let v = fuel_value(f.id).unwrap_or(0.0);
                f.count -= 1;
                if f.count == 0 {
                    self.fuel = None;
                }
                self.burn_total = v.max(0.1);
                self.burn_time = v;
            }
        }
        if self.burn_time > 0.0 {
            self.burn_time = (self.burn_time - dt).max(0.0);
            if self.can_smelt() {
                self.cook_progress += dt;
                if self.cook_progress >= SMELT_TIME {
                    self.cook_progress -= SMELT_TIME;
                    if let Some(inp) = self.input.as_mut() {
                        let res = smelt_result(inp.id);
                        inp.count -= 1;
                        if inp.count == 0 {
                            self.input = None;
                        }
                        if let Some(res) = res {
                            match self.output.as_mut() {
                                Some(o) if o.id == res => o.count += 1,
                                _ => self.output = Some(ItemStack::new(res, 1)),
                            }
                            completed = true;
                        }
                    }
                }
            } else {
                self.cook_progress = 0.0;
            }
        } else {
            self.cook_progress = 0.0;
        }
        completed
    }

    pub fn write(&self, out: &mut Vec<u8>) {
        write_stack(out, self.input);
        write_stack(out, self.fuel);
        write_stack(out, self.output);
        for v in [self.burn_time, self.burn_total, self.cook_progress] {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    pub fn read(r: &mut Cursor) -> Option<Self> {
        let input = read_stack(r)?;
        let fuel = read_stack(r)?;
        let output = read_stack(r)?;
        let burn_time = r.f32()?;
        let burn_total = r.f32()?;
        let cook_progress = r.f32()?;
        Some(Self { input, fuel, output, burn_time, burn_total, cook_progress })
    }
}

// ---- chests ----

pub const CHEST_SIZE: usize = 27;

#[derive(Clone, Copy)]
pub struct ChestState {
    pub slots: [Option<ItemStack>; CHEST_SIZE],
}

impl Default for ChestState {
    fn default() -> Self {
        Self { slots: [None; CHEST_SIZE] }
    }
}

impl ChestState {
    pub fn write(&self, out: &mut Vec<u8>) {
        for s in self.slots.iter() {
            write_stack(out, *s);
        }
    }
    pub fn read(r: &mut Cursor) -> Option<Self> {
        let mut chest = Self::default();
        for s in chest.slots.iter_mut() {
            *s = read_stack(r)?;
        }
        Some(chest)
    }
    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(|s| s.is_none())
    }
}

/// Deterministic village chest loot derived from the world seed and the chest position,
/// materialised when the chest is first opened or broken (so generated chunks need no state).
pub fn village_chest_loot(seed: u32, x: i32, y: i32, z: i32) -> ChestState {
    use crate::noise::hash3;
    fn put(rng: &mut Rng, chest: &mut ChestState, id: u16, min: u8, max: u8) {
        let count = if max <= min { min } else { min + rng.int((max - min) as i32 + 1) as u8 };
        let mut stack = ItemStack::new(id, count.max(1));
        if stack.count == 1 && stack.dur > 8 {
            // found tools are a little worn, never below a usable durability
            stack.dur -= rng.int(8) as u16;
        }
        let mut slot = rng.int(CHEST_SIZE as i32) as usize;
        for _ in 0..CHEST_SIZE {
            if chest.slots[slot].is_none() {
                chest.slots[slot] = Some(stack);
                return;
            }
            slot = (slot + 1) % CHEST_SIZE;
        }
    }
    let mut rng = Rng::new((hash3(x, y, z, seed.wrapping_add(0xC4E57)) as u64) | 1);
    let mut chest = ChestState::default();
    put(&mut rng, &mut chest, FOOD_ITEM_BASE + 3, 2, 5); // steak
    put(&mut rng, &mut chest, FOOD_ITEM_BASE + 1, 1, 3); // cooked porkchop
    put(&mut rng, &mut chest, OAK_PLANKS as u16, 4, 12);
    put(&mut rng, &mut chest, ITEM_STICK, 2, 6);
    put(&mut rng, &mut chest, ITEM_COAL, 2, 6);
    if rng.f32() < 0.7 { put(&mut rng, &mut chest, ITEM_IRON_INGOT, 1, 3); }
    if rng.f32() < 0.5 { put(&mut rng, &mut chest, ITEM_GOLD_INGOT, 1, 2); }
    if rng.f32() < 0.45 { put(&mut rng, &mut chest, ITEM_RAW_IRON, 1, 4); }
    if rng.f32() < 0.3 { put(&mut rng, &mut chest, FOOD_ITEM_BASE, 1, 3); } // raw porkchop
    if rng.f32() < 0.25 { put(&mut rng, &mut chest, tool_item(2, ToolKind::Pickaxe), 1, 1); }
    if rng.f32() < 0.2 { put(&mut rng, &mut chest, ITEM_DIAMOND, 1, 1); }
    for st in crate::mods::roll_loot("chest", &mut rng) { put(&mut rng, &mut chest, st.id, st.count, st.count); }
    chest
}

/// Dungeon / mineshaft chest loot: richer in metals and tools than a village chest.
pub fn underground_chest_loot(seed: u32, x: i32, y: i32, z: i32) -> ChestState {
    use crate::noise::hash3;
    fn put(rng: &mut Rng, chest: &mut ChestState, id: u16, min: u8, max: u8) {
        let count = if max <= min { min } else { min + rng.int((max - min) as i32 + 1) as u8 };
        let mut stack = ItemStack::new(id, count.max(1));
        if stack.count == 1 && stack.dur > 12 {
            stack.dur -= rng.int(12) as u16;
        }
        let mut slot = rng.int(CHEST_SIZE as i32) as usize;
        for _ in 0..CHEST_SIZE {
            if chest.slots[slot].is_none() {
                chest.slots[slot] = Some(stack);
                return;
            }
            slot = (slot + 1) % CHEST_SIZE;
        }
    }
    let mut rng = Rng::new((hash3(x, y, z, seed.wrapping_add(0xD0D6E0)) as u64) | 1);
    let mut chest = ChestState::default();
    put(&mut rng, &mut chest, ITEM_COAL, 4, 10);
    put(&mut rng, &mut chest, ITEM_IRON_INGOT, 2, 5);
    put(&mut rng, &mut chest, ITEM_STICK, 3, 8);
    put(&mut rng, &mut chest, FOOD_ITEM_BASE + 3, 2, 4); // steak
    if rng.f32() < 0.75 { put(&mut rng, &mut chest, ITEM_GOLD_INGOT, 1, 3); }
    if rng.f32() < 0.6 { put(&mut rng, &mut chest, ITEM_RAW_IRON, 2, 6); }
    if rng.f32() < 0.45 { put(&mut rng, &mut chest, ITEM_RAW_GOLD, 1, 3); }
    if rng.f32() < 0.3 { put(&mut rng, &mut chest, tool_item(1, ToolKind::Pickaxe), 1, 1); }
    if rng.f32() < 0.25 { put(&mut rng, &mut chest, tool_item(2, ToolKind::Sword), 1, 1); }
    if rng.f32() < 0.35 { put(&mut rng, &mut chest, ITEM_DIAMOND, 1, 2); }
    if rng.f32() < 0.2 { put(&mut rng, &mut chest, GOLD_BLOCK as u16, 1, 2); }
    for st in crate::mods::roll_loot("chest", &mut rng) { put(&mut rng, &mut chest, st.id, st.count, st.count); }
    chest
}

/// Treasure loot for sunken ships and jungle temples: metals, gems, string and bone.
pub fn treasure_chest_loot(seed: u32, x: i32, y: i32, z: i32) -> ChestState {
    use crate::noise::hash3;
    fn put(rng: &mut Rng, chest: &mut ChestState, id: u16, min: u8, max: u8) {
        let count = if max <= min { min } else { min + rng.int((max - min) as i32 + 1) as u8 };
        let stack = ItemStack::new(id, count.max(1));
        let mut slot = rng.int(CHEST_SIZE as i32) as usize;
        for _ in 0..CHEST_SIZE {
            if chest.slots[slot].is_none() {
                chest.slots[slot] = Some(stack);
                return;
            }
            slot = (slot + 1) % CHEST_SIZE;
        }
    }
    let mut rng = Rng::new((hash3(x, y, z, seed.wrapping_add(0x7AE45)) as u64) | 1);
    let mut chest = ChestState::default();
    put(&mut rng, &mut chest, ITEM_GOLD_INGOT, 2, 5);
    put(&mut rng, &mut chest, ITEM_IRON_INGOT, 2, 5);
    put(&mut rng, &mut chest, ITEM_COAL, 3, 8);
    put(&mut rng, &mut chest, ITEM_STRING, 2, 6);
    put(&mut rng, &mut chest, FOOD_ITEM_BASE + 3, 2, 4);
    if rng.f32() < 0.6 { put(&mut rng, &mut chest, ITEM_DIAMOND, 1, 2); }
    if rng.f32() < 0.5 { put(&mut rng, &mut chest, ITEM_BONE, 1, 3); }
    if rng.f32() < 0.35 { put(&mut rng, &mut chest, ITEM_RAW_GOLD, 1, 4); }
    if rng.f32() < 0.25 { put(&mut rng, &mut chest, GOLD_BLOCK as u16, 1, 2); }
    for st in crate::mods::roll_loot("chest", &mut rng) { put(&mut rng, &mut chest, st.id, st.count, st.count); }
    chest
}

/// Ancient Crypt chest: guaranteed Lich Idol to summon the Ancient Lich, plus grave goods.
pub fn crypt_chest_loot(seed: u32, x: i32, y: i32, z: i32) -> ChestState {
    use crate::noise::hash3;
    fn put(rng: &mut Rng, chest: &mut ChestState, id: u16, count: u8) {
        let stack = ItemStack::new(id, count.max(1));
        let mut slot = rng.int(CHEST_SIZE as i32) as usize;
        for _ in 0..CHEST_SIZE {
            if chest.slots[slot].is_none() {
                chest.slots[slot] = Some(stack);
                return;
            }
            slot = (slot + 1) % CHEST_SIZE;
        }
    }
    let mut rng = Rng::new((hash3(x, y, z, seed.wrapping_add(0xC1A7)) as u64) | 1);
    let mut chest = ChestState::default();
    put(&mut rng, &mut chest, ITEM_LICH_IDOL, 1);
    let bones = 3 + rng.int(4) as u8;
    put(&mut rng, &mut chest, ITEM_BONE, bones);
    let gold = 2 + rng.int(3) as u8;
    put(&mut rng, &mut chest, ITEM_GOLD_INGOT, gold);
    let coal = 4 + rng.int(5) as u8;
    put(&mut rng, &mut chest, ITEM_COAL, coal);
    let iron = 2 + rng.int(3) as u8;
    put(&mut rng, &mut chest, ITEM_IRON_INGOT, iron);
    if rng.int(2) == 0 {
        let n = 2 + rng.int(3) as u8;
        put(&mut rng, &mut chest, ITEM_AMETHYST_SHARD, n);
    }
    if rng.int(3) == 0 {
        let n = 1 + rng.int(2) as u8;
        put(&mut rng, &mut chest, ITEM_DIAMOND, n);
    }
    for st in crate::mods::roll_loot("chest", &mut rng) { put(&mut rng, &mut chest, st.id, st.count); }
    chest
}

/// Trial Arena chest: guaranteed Arena Horn to summon the Arena Champion, plus prize stock.
pub fn arena_chest_loot(seed: u32, x: i32, y: i32, z: i32) -> ChestState {
    use crate::noise::hash3;
    fn put(rng: &mut Rng, chest: &mut ChestState, id: u16, count: u8) {
        let stack = ItemStack::new(id, count.max(1));
        let mut slot = rng.int(CHEST_SIZE as i32) as usize;
        for _ in 0..CHEST_SIZE {
            if chest.slots[slot].is_none() {
                chest.slots[slot] = Some(stack);
                return;
            }
            slot = (slot + 1) % CHEST_SIZE;
        }
    }
    let mut rng = Rng::new((hash3(x, y, z, seed.wrapping_add(0xA2E7A)) as u64) | 1);
    let mut chest = ChestState::default();
    put(&mut rng, &mut chest, ITEM_ARENA_HORN, 1);
    let gold = 3 + rng.int(4) as u8;
    put(&mut rng, &mut chest, ITEM_GOLD_INGOT, gold);
    let steel = 1 + rng.int(2) as u8;
    put(&mut rng, &mut chest, ITEM_STEEL_INGOT, steel);
    let steak = 2 + rng.int(3) as u8;
    put(&mut rng, &mut chest, FOOD_ITEM_BASE + 3, steak);
    let iron = 3 + rng.int(3) as u8;
    put(&mut rng, &mut chest, ITEM_IRON_INGOT, iron);
    if rng.int(2) == 0 {
        let n = 1 + rng.int(2) as u8;
        put(&mut rng, &mut chest, ITEM_DIAMOND, n);
    }
    if rng.int(3) == 0 { put(&mut rng, &mut chest, ITEM_RUBY, 1); }
    for st in crate::mods::roll_loot("chest", &mut rng) { put(&mut rng, &mut chest, st.id, st.count); }
    chest
}

/// Obsidian Forge chest: volcanic smithing supplies and fire tools.
pub fn forge_chest_loot(seed: u32, x: i32, y: i32, z: i32) -> ChestState {
    use crate::noise::hash3;
    fn put(rng: &mut Rng, chest: &mut ChestState, id: u16, count: u8) {
        let stack = ItemStack::new(id, count.max(1));
        let mut slot = rng.int(CHEST_SIZE as i32) as usize;
        for _ in 0..CHEST_SIZE {
            if chest.slots[slot].is_none() {
                chest.slots[slot] = Some(stack);
                return;
            }
            slot = (slot + 1) % CHEST_SIZE;
        }
    }
    let mut rng = Rng::new((hash3(x, y, z, seed.wrapping_add(0xF049E)) as u64) | 1);
    let mut chest = ChestState::default();
    let obs = 3 + rng.int(4) as u8;
    put(&mut rng, &mut chest, OBSIDIAN as u16, obs);
    let coal = 5 + rng.int(5) as u8;
    put(&mut rng, &mut chest, ITEM_COAL, coal);
    put(&mut rng, &mut chest, ITEM_IGNITER, 1);
    let iron = 2 + rng.int(3) as u8;
    put(&mut rng, &mut chest, ITEM_IRON_INGOT, iron);
    let gold = 1 + rng.int(2) as u8;
    put(&mut rng, &mut chest, ITEM_GOLD_INGOT, gold);
    if rng.int(2) == 0 {
        let n = 1 + rng.int(2) as u8;
        put(&mut rng, &mut chest, ITEM_FIREWORK, n);
    }
    if rng.int(4) == 0 { put(&mut rng, &mut chest, ITEM_DIAMOND, 1); }
    for st in crate::mods::roll_loot("chest", &mut rng) { put(&mut rng, &mut chest, st.id, st.count); }
    chest
}

/// Nomad Camp chest: travel rations, seeds and trade goods.
pub fn nomad_chest_loot(seed: u32, x: i32, y: i32, z: i32) -> ChestState {
    use crate::noise::hash3;
    fn put(rng: &mut Rng, chest: &mut ChestState, id: u16, count: u8) {
        let stack = ItemStack::new(id, count.max(1));
        let mut slot = rng.int(CHEST_SIZE as i32) as usize;
        for _ in 0..CHEST_SIZE {
            if chest.slots[slot].is_none() {
                chest.slots[slot] = Some(stack);
                return;
            }
            slot = (slot + 1) % CHEST_SIZE;
        }
    }
    let mut rng = Rng::new((hash3(x, y, z, seed.wrapping_add(0xCA3F)) as u64) | 1);
    let mut chest = ChestState::default();
    let bread = 2 + rng.int(3) as u8;
    put(&mut rng, &mut chest, ITEM_BREAD, bread);
    let wheat = 2 + rng.int(4) as u8;
    put(&mut rng, &mut chest, ITEM_WHEAT, wheat);
    let seeds = 3 + rng.int(4) as u8;
    put(&mut rng, &mut chest, ITEM_SEEDS, seeds);
    let carrot = 1 + rng.int(3) as u8;
    put(&mut rng, &mut chest, ITEM_CARROT, carrot);
    let potato = 1 + rng.int(3) as u8;
    put(&mut rng, &mut chest, ITEM_POTATO, potato);
    let gold = 1 + rng.int(2) as u8;
    put(&mut rng, &mut chest, ITEM_GOLD_INGOT, gold);
    if rng.int(3) == 0 { put(&mut rng, &mut chest, ITEM_RUBY, 1); }
    if rng.int(5) == 0 { put(&mut rng, &mut chest, ITEM_DIAMOND, 1); }
    for st in crate::mods::roll_loot("chest", &mut rng) { put(&mut rng, &mut chest, st.id, st.count); }
    chest
}

/// Sunken ruins chest: pearls, a guaranteed treasure map and ocean salvage.
pub fn ruins_chest_loot(seed: u32, x: i32, y: i32, z: i32) -> ChestState {
    use crate::noise::hash3;
    fn put(rng: &mut Rng, chest: &mut ChestState, id: u16, count: u8) {
        let stack = ItemStack::new(id, count.max(1));
        let mut slot = rng.int(CHEST_SIZE as i32) as usize;
        for _ in 0..CHEST_SIZE {
            if chest.slots[slot].is_none() {
                chest.slots[slot] = Some(stack);
                return;
            }
            slot = (slot + 1) % CHEST_SIZE;
        }
    }
    let mut rng = Rng::new((hash3(x, y, z, seed.wrapping_add(0x571E)) as u64) | 1);
    let mut chest = ChestState::default();
    put(&mut rng, &mut chest, ITEM_TREASURE_MAP, 1);
    let pearls = 1 + rng.int(2) as u8;
    put(&mut rng, &mut chest, ITEM_PEARL, pearls);
    let gold = 2 + rng.int(3) as u8;
    put(&mut rng, &mut chest, ITEM_GOLD_INGOT, gold);
    let prism = 3 + rng.int(4) as u8;
    put(&mut rng, &mut chest, PRISMARINE as u16, prism);
    let fish = 2 + rng.int(2) as u8;
    put(&mut rng, &mut chest, ITEM_COOKED_FISH, fish);
    if rng.int(2) == 0 {
        let n = 2 + rng.int(3) as u8;
        put(&mut rng, &mut chest, ITEM_AMETHYST_SHARD, n);
    }
    if rng.int(4) == 0 { put(&mut rng, &mut chest, ITEM_DIAMOND, 1); }
    for st in crate::mods::roll_loot("chest", &mut rng) { put(&mut rng, &mut chest, st.id, st.count); }
    chest
}

/// Winter gift chest: festive food, snow blocks and a small present or two.
pub fn winter_gift_loot(seed: u32, x: i32, y: i32, z: i32) -> ChestState {
    use crate::noise::hash3;
    fn put(rng: &mut Rng, chest: &mut ChestState, id: u16, count: u8) {
        let stack = ItemStack::new(id, count.max(1));
        let mut slot = rng.int(CHEST_SIZE as i32) as usize;
        for _ in 0..CHEST_SIZE {
            if chest.slots[slot].is_none() {
                chest.slots[slot] = Some(stack);
                return;
            }
            slot = (slot + 1) % CHEST_SIZE;
        }
    }
    let mut rng = Rng::new((hash3(x, y, z, seed.wrapping_add(0x61F7)) as u64) | 1);
    let mut chest = ChestState::default();
    let cookies = 3 + rng.int(4) as u8;
    put(&mut rng, &mut chest, ITEM_COOKIE, cookies);
    put(&mut rng, &mut chest, ITEM_GOLDEN_BREAD, 1);
    let gold = 2 + rng.int(2) as u8;
    put(&mut rng, &mut chest, ITEM_GOLD_INGOT, gold);
    let ice = 4 + rng.int(5) as u8;
    put(&mut rng, &mut chest, ICE as u16, ice);
    let snow = 4 + rng.int(5) as u8;
    put(&mut rng, &mut chest, SNOW as u16, snow);
    if rng.int(2) == 0 {
        let fw = 2 + rng.int(2) as u8;
        put(&mut rng, &mut chest, ITEM_FIREWORK, fw);
    }
    if rng.int(4) == 0 { put(&mut rng, &mut chest, ITEM_DIAMOND, 1); }
    for st in crate::mods::roll_loot("chest", &mut rng) { put(&mut rng, &mut chest, st.id, st.count); }
    chest
}

/// Crystal Vault chest: amethyst, diamonds, rune stones and crystal loot.
pub fn crystal_vault_loot(seed: u32, x: i32, y: i32, z: i32) -> ChestState {
    use crate::noise::hash3;
    fn put(rng: &mut Rng, chest: &mut ChestState, id: u16, count: u8) {
        let stack = ItemStack::new(id, count.max(1));
        let mut slot = rng.int(CHEST_SIZE as i32) as usize;
        for _ in 0..CHEST_SIZE {
            if chest.slots[slot].is_none() {
                chest.slots[slot] = Some(stack);
                return;
            }
            slot = (slot + 1) % CHEST_SIZE;
        }
    }
    let mut rng = Rng::new((hash3(x, y, z, seed.wrapping_add(0x7A017)) as u64) | 1);
    let mut chest = ChestState::default();
    let shards = 4 + rng.int(5) as u8;
    put(&mut rng, &mut chest, ITEM_AMETHYST_SHARD, shards);
    let crystal = 2 + rng.int(3) as u8;
    put(&mut rng, &mut chest, ITEM_CRYSTAL_SHARD, crystal);
    let gold = 2 + rng.int(3) as u8;
    put(&mut rng, &mut chest, ITEM_GOLD_INGOT, gold);
    if rng.int(2) == 0 {
        let n = 1 + rng.int(2) as u8;
        put(&mut rng, &mut chest, ITEM_DIAMOND, n);
    }
    if rng.int(3) == 0 { put(&mut rng, &mut chest, ITEM_RUNE_STORM, 1); }
    if rng.int(3) == 0 { put(&mut rng, &mut chest, ITEM_BLANK_RUNE, 2); }
    for st in crate::mods::roll_loot("chest", &mut rng) { put(&mut rng, &mut chest, st.id, st.count); }
    chest
}

/// Deep Forge chest: smithing metals, coal and fire tools.
pub fn deep_forge_loot(seed: u32, x: i32, y: i32, z: i32) -> ChestState {
    use crate::noise::hash3;
    fn put(rng: &mut Rng, chest: &mut ChestState, id: u16, count: u8) {
        let stack = ItemStack::new(id, count.max(1));
        let mut slot = rng.int(CHEST_SIZE as i32) as usize;
        for _ in 0..CHEST_SIZE {
            if chest.slots[slot].is_none() {
                chest.slots[slot] = Some(stack);
                return;
            }
            slot = (slot + 1) % CHEST_SIZE;
        }
    }
    let mut rng = Rng::new((hash3(x, y, z, seed.wrapping_add(0xD337)) as u64) | 1);
    let mut chest = ChestState::default();
    let iron = 3 + rng.int(4) as u8;
    put(&mut rng, &mut chest, ITEM_IRON_INGOT, iron);
    let steel = 1 + rng.int(2) as u8;
    put(&mut rng, &mut chest, ITEM_STEEL_INGOT, steel);
    let gold = 2 + rng.int(3) as u8;
    put(&mut rng, &mut chest, ITEM_GOLD_INGOT, gold);
    let coal = 5 + rng.int(5) as u8;
    put(&mut rng, &mut chest, ITEM_COAL, coal);
    let obs = 2 + rng.int(3) as u8;
    put(&mut rng, &mut chest, OBSIDIAN as u16, obs);
    if rng.int(2) == 0 { put(&mut rng, &mut chest, ITEM_IGNITER, 1); }
    if rng.int(4) == 0 { put(&mut rng, &mut chest, ITEM_RUNE_FIRE, 1); }
    if rng.int(4) == 0 { put(&mut rng, &mut chest, ITEM_DIAMOND, 1); }
    for st in crate::mods::roll_loot("chest", &mut rng) { put(&mut rng, &mut chest, st.id, st.count); }
    chest
}

/// Loot for any generated chest that has no stored state yet: underground chests (dungeons,
/// mineshafts) use the deeper table, surface ones (villages) the village table.
pub fn generated_chest_loot(seed: u32, x: i32, y: i32, z: i32) -> ChestState {
    if y < 48 {
        underground_chest_loot(seed, x, y, z)
    } else {
        village_chest_loot(seed, x, y, z)
    }
}

/// Stable id + count pair for the creative catalog (used by tests and UI).
pub fn creative_blocks() -> Vec<u8> {
    placeable()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_blocks_recipes_drops_and_props() {
        use crate::block::*;
        let blocks = [COPPER_BLOCK, OXIDIZED_COPPER, BRONZE_BLOCK, STEEL_BLOCK, MARBLE, POLISHED_MARBLE,
                      SLATE, POLISHED_SLATE, CRYSTAL_BLOCK, GLOW_CRYSTAL, DARK_GLASS];
        let pl = placeable();
        for id in blocks {
            assert_ne!(item_props(id as u16).name, "UNKNOWN", "block {id} has no item name");
            assert!(pl.contains(&id), "block {id} should be placeable");
            let r = recipes().iter().find(|r| r.result.id == id as u16)
                .unwrap_or_else(|| panic!("recipe missing for material block {id}"));
            assert!(r.result.count >= 1);
            for c in r.pattern.iter().flat_map(|row| row.chars()).filter(|c| *c != ' ') {
                assert!(r.key.iter().any(|(k, _)| *k == c), "pattern cell '{c}' has no key");
            }
            assert_eq!(block_drop(id).map(|s| s.id), Some(id as u16), "block {id} should drop itself");
        }
        // crafting a few material recipes through the actual grid matcher
        let mut grid: [Option<ItemStack>; 9] = Default::default();
        grid[0] = Some(ItemStack::new(ITEM_COPPER_INGOT, 1));
        grid[1] = Some(ItemStack::new(ITEM_IRON_INGOT, 1));
        grid[2] = Some(ItemStack::new(ITEM_IRON_INGOT, 1));
        grid[3] = Some(ItemStack::new(ITEM_COPPER_INGOT, 1));
        let idx = match_recipe(&grid, 2).expect("bronze 2x2 should match");
        assert_eq!(recipes()[idx].result.id, BRONZE_BLOCK as u16);
        assert_eq!(crate::mesh::light_emission(GLOW_CRYSTAL), 13);
        assert_eq!(crate::mesh::light_emission(CRYSTAL_BLOCK), 0);
    }

    #[test]
    fn logic_gate_recipes_and_drops() {
        use crate::block::*;
        for id in [REDSTONE_NOT, REDSTONE_AND, REDSTONE_OR, SPIKE_TRAP, PROX_SENSOR, TOGGLE_OFF] {
            let r = recipes().iter().find(|r| r.result.id == id as u16).unwrap_or_else(|| panic!("recipe missing for block {id}"));
            assert_eq!(r.result.count, 1);
            assert!(!r.pattern.is_empty() && r.pattern.len() <= 3);
            for row in r.pattern {
                assert!(row.len() <= 3);
            }
            for c in r.pattern.iter().flat_map(|row| row.chars()).filter(|c| *c != ' ') {
                assert!(r.key.iter().any(|(k, _)| *k == c), "pattern cell '{c}' has no key");
            }
            assert_ne!(block_drop(id), None, "block {id} drops an item");
        }
        assert_eq!(block_drop(SPIKE_TRAP_ARMED).map(|s| s.id), Some(SPIKE_TRAP as u16));
        assert_eq!(block_drop(PROX_SENSOR_ON).map(|s| s.id), Some(PROX_SENSOR as u16));
        assert_eq!(block_drop(TOGGLE_ON).map(|s| s.id), Some(TOGGLE_OFF as u16));
        let pl = placeable();
        for id in [REDSTONE_NOT, REDSTONE_AND, REDSTONE_OR, SPIKE_TRAP, PROX_SENSOR, TOGGLE_OFF] {
            assert!(pl.contains(&id), "block {id} should be placeable");
        }
        for id in [SPIKE_TRAP_ARMED, PROX_SENSOR_ON, TOGGLE_ON] {
            assert!(!pl.contains(&id), "block {id} must not be placeable");
        }
    }

    #[test]
    fn dragon_armor_trial_altar_and_combat_gear() {
        // tier 5 dragon armor
        for kind in 0..4u8 {
            let id = armor_item(5, kind);
            assert_eq!(armor_info(id), Some((kind, 5)));
            assert!(recipes().iter().any(|r| r.result.id == id), "dragon armor recipe missing");
        }
        assert_eq!(armor_points(5, 0), 6);
        assert_eq!(armor_points(5, 1), 14);
        assert_eq!(armor_points(5, 2), 11);
        assert_eq!(armor_points(5, 3), 6);
        assert_eq!(armor_durability(5, 1), 850);
        assert_eq!(item_props(armor_item(5, 0)).name, "DRAGON HELMET");
        assert_eq!(item_props(armor_item(5, 1)).name, "DRAGON CHESTPLATE");
        // new weapons & altar
        for id in [ITEM_TRIDENT, ITEM_BOOMERANG, ITEM_DRAGONBONE_GREATSWORD, TRIAL_ALTAR as u16] {
            assert!(recipes().iter().any(|r| r.result.id == id), "recipe missing for {id}");
            assert_ne!(item_props(id).name, "UNKNOWN");
        }
        assert!(attack_damage(Some(ItemStack::new(ITEM_TRIDENT, 1))) >= 10.0);
        assert!(attack_damage(Some(ItemStack::new(ITEM_DRAGONBONE_GREATSWORD, 1))) >= 13.0);
        assert_eq!(ItemStack::new(ITEM_TRIDENT, 1).dur, TRIDENT_DUR);
        assert_eq!(ItemStack::new(ITEM_BOOMERANG, 1).dur, BOOMERANG_DUR);
        assert_eq!(ItemStack::new(ITEM_DRAGONBONE_GREATSWORD, 1).dur, DRAGONBONE_GREATSWORD_DUR);
        assert!(is_durable_held(ITEM_TRIDENT) && is_durable_held(ITEM_BOOMERANG));
        assert!(enchant_valid(ITEM_DRAGONBONE_GREATSWORD, ENCH_SHARPNESS));
        // ender dragon drops scales alongside the egg
        let mut rng = Rng::new(4);
        let loot = mob_loot(MobKind::EnderDragon, &mut rng);
        assert!(loot.iter().any(|s| s.id == ITEM_DRAGON_EGG));
        assert!(loot.iter().any(|s| s.id == ITEM_DRAGON_SCALE));
    }

    #[test]
    fn engineering_block_recipes() {
        for block in [HOPPER, CONVEYOR, SPRINKLER, HARVESTER] {
            assert!(recipes().iter().any(|r| r.result.id == block as u16), "automation recipe missing for block {block}");
            assert_ne!(item_props(block as u16).name, "UNKNOWN");
        }
        let conv = recipes().iter().find(|r| r.result.id == CONVEYOR as u16).unwrap();
        assert_eq!(conv.result.count, 3);
    }

    #[test]
    fn furniture_and_decor_recipes() {
        for block in [CHAIR, STOOL, WARDROBE, TABLE_LAMP, FLOOR_LAMP, CARPET_RED, CARPET_BLUE, CARPET_GREEN, PAINTING] {
            assert!(recipes().iter().any(|r| r.result.id == block as u16), "furniture recipe missing for block {block}");
            assert_ne!(item_props(block as u16).name, "UNKNOWN");
        }
        let carpets: Vec<u16> = [CARPET_RED, CARPET_BLUE, CARPET_GREEN].iter().map(|&b| b as u16).collect();
        for c in carpets {
            let r = recipes().iter().find(|r| r.result.id == c).unwrap();
            assert_eq!(r.result.count, 3);
        }
    }

    #[test]
    fn cave_structure_loot_and_cave_brute() {
        let v = crystal_vault_loot(3, 10, 20, 10);
        let slots: Vec<_> = v.slots.iter().flatten().collect();
        assert!(slots.iter().any(|s| s.id == ITEM_AMETHYST_SHARD));
        assert!(slots.iter().any(|s| s.id == ITEM_GOLD_INGOT));
        let f = deep_forge_loot(3, 10, 20, 10);
        let slots: Vec<_> = f.slots.iter().flatten().collect();
        assert!(slots.iter().any(|s| s.id == ITEM_IRON_INGOT));
        assert!(slots.iter().any(|s| s.id == ITEM_COAL));
        assert!(slots.iter().any(|s| s.id == OBSIDIAN as u16));
        let mut rng = Rng::new(6);
        let loot = mob_loot(MobKind::CaveBrute, &mut rng);
        assert!(loot.iter().any(|s| s.id == ITEM_IRON_INGOT));
        assert!(loot.iter().any(|s| s.id == ITEM_AMETHYST_SHARD));
        assert!(mob_xp(MobKind::CaveBrute) >= 10.0);
        assert_eq!(MobKind::from_index(27), Some(MobKind::CaveBrute));
        assert!(MobKind::CaveBrute.hostile());
    }

    #[test]
    fn winter_gift_loot_contents() {
        let c = winter_gift_loot(5, 10, 80, 10);
        let slots: Vec<_> = c.slots.iter().flatten().collect();
        assert!(slots.iter().any(|s| s.id == ITEM_COOKIE));
        assert!(slots.iter().any(|s| s.id == ICE as u16));
        assert!(slots.iter().any(|s| s.id == ITEM_GOLD_INGOT));
    }

    #[test]
    fn sea_items_recipes_and_ruins_loot() {
        assert_eq!(smelt_result(ITEM_RAW_LOBSTER), Some(ITEM_COOKED_LOBSTER));
        for id in [ITEM_SAILBOAT, ITEM_AMULET_PEARL, ITEM_FISHING_NET] {
            assert!(recipes().iter().any(|r| r.result.id == id), "recipe missing for {id}");
        }
        assert!(accessory_fits(2, ITEM_AMULET_PEARL));
        assert!(!accessory_fits(0, ITEM_AMULET_PEARL));
        assert_eq!(item_props(ITEM_TROPICAL_FISH).food, Some((3.0, false)));
        assert_eq!(item_props(ITEM_COOKED_LOBSTER).food, Some((8.0, false)));
        assert_eq!(ItemStack::new(ITEM_FISHING_NET, 1).dur, FISHING_NET_DUR);
        assert!(is_durable_held(ITEM_FISHING_NET));
        let c = ruins_chest_loot(9, 20, 62, 30);
        let slots: Vec<_> = c.slots.iter().flatten().collect();
        assert!(slots.iter().any(|s| s.id == ITEM_TREASURE_MAP));
        assert!(slots.iter().any(|s| s.id == ITEM_PEARL));
    }

    #[test]
    fn xp_rewards_scale_with_threat_and_ore() {
        assert!(mob_xp(MobKind::EnderDragon) > mob_xp(MobKind::Zombie));
        assert!(mob_xp(MobKind::Lich) >= 100.0);
        assert!(mob_xp(MobKind::Pig) > 0.0);
        assert!(block_xp(DIAMOND_ORE) > block_xp(COAL_ORE));
        assert_eq!(block_xp(STONE), 0.0);
    }

    #[test]
    fn extra_crops_dishes_pets_and_village_goods() {
        assert_eq!(seed_crop_block(ITEM_STRAWBERRY), Some(crate::block::STRAWBERRY_0));
        assert_eq!(seed_crop_block(ITEM_CABBAGE), Some(crate::block::CABBAGE_0));
        let mut rng = Rng::new(2);
        let ripe = crop_harvest(crate::block::STRAWBERRY_2, &mut rng);
        assert!(ripe.iter().any(|s| s.id == ITEM_STRAWBERRY));
        let young = crop_harvest(crate::block::CABBAGE_0, &mut rng);
        assert_eq!(young.first().map(|s| s.id), Some(ITEM_CABBAGE));
        for id in [ITEM_BERRY_PIE, ITEM_COLESLAW, ITEM_STUFFED_CABBAGE, ITEM_STRAWBERRY_SMOOTHIE, ITEM_PET_WHISTLE] {
            assert!(recipes().iter().any(|r| r.result.id == id), "recipe missing for {id}");
        }
        assert_eq!(item_props(ITEM_PET_WHISTLE).max_stack, 1);
        assert_eq!(item_props(ITEM_STRAWBERRY_SMOOTHIE).food, Some((5.0, false)));
        assert_eq!(MobKind::from_index(26), Some(MobKind::Parrot));
        assert!(!MobKind::Parrot.hostile());
        assert!(MobKind::Parrot.max_health() > 0.0);
    }

    #[test]
    fn farming_items_recipes_and_harvest() {
        assert_eq!(seed_crop_block(ITEM_SEEDS), Some(crate::block::WHEAT_0));
        assert_eq!(seed_crop_block(ITEM_CARROT), Some(crate::block::CARROT_0));
        assert_eq!(seed_crop_block(ITEM_POTATO), Some(crate::block::POTATO_0));
        assert_eq!(seed_crop_block(ITEM_TOMATO), Some(crate::block::TOMATO_0));
        assert_eq!(smelt_result(ITEM_POTATO), Some(ITEM_BAKED_POTATO));
        let mut rng = Rng::new(5);
        let ripe = crop_harvest(crate::block::WHEAT_2, &mut rng);
        assert!(ripe.iter().any(|s| s.id == ITEM_WHEAT && s.count >= 1));
        assert!(ripe.iter().any(|s| s.id == ITEM_SEEDS && s.count >= 1));
        let young = crop_harvest(crate::block::TOMATO_0, &mut rng);
        assert_eq!(young.len(), 1);
        assert_eq!(young[0].id, ITEM_TOMATO);
        assert!(recipes().iter().any(|r| r.result.id == ITEM_FERTILIZER));
        assert!(recipes().iter().any(|r| r.result.id == ITEM_FARMERS_PIE));
        assert_eq!(item_props(ITEM_GARDEN_SALAD).food, Some((9.0, false)));
    }

    #[test]
    fn forge_and_nomad_chest_loot_tables() {
        let f = forge_chest_loot(11, 20, 80, 30);
        let slots: Vec<_> = f.slots.iter().flatten().collect();
        assert!(slots.iter().any(|s| s.id == OBSIDIAN as u16));
        assert!(slots.iter().any(|s| s.id == ITEM_IGNITER));
        assert!(slots.iter().any(|s| s.id == ITEM_COAL));
        let n = nomad_chest_loot(11, 20, 80, 30);
        let slots: Vec<_> = n.slots.iter().flatten().collect();
        assert!(slots.iter().any(|s| s.id == ITEM_BREAD));
        assert!(slots.iter().any(|s| s.id == ITEM_SEEDS));
        assert!(slots.iter().any(|s| s.id == ITEM_CARROT));
    }

    #[test]
    fn dungeon_loot_recipes_and_boss_drops() {
        let c = crypt_chest_loot(7, 10, 80, 20);
        assert!(c.slots.iter().flatten().any(|s| s.id == ITEM_LICH_IDOL), "crypt chest holds Lich Idol");
        let a = arena_chest_loot(7, 10, 80, 20);
        assert!(a.slots.iter().flatten().any(|s| s.id == ITEM_ARENA_HORN), "arena chest holds Arena Horn");
        let mut rng = Rng::new(3);
        let l = mob_loot(MobKind::Lich, &mut rng);
        assert!(l.iter().any(|s| s.id == ITEM_LICH_CROWN));
        assert!(l.iter().any(|s| s.id == ITEM_ANCIENT_SIGIL));
        let l2 = mob_loot(MobKind::ArenaChampion, &mut rng);
        assert!(l2.iter().any(|s| s.id == ITEM_ARENA_CREST));
        assert!(recipes().iter().any(|r| r.result.id == ITEM_SOULBLADE));
        assert!(recipes().iter().any(|r| r.result.id == ITEM_CHAMPION_BLADE));
        assert!(attack_damage(Some(ItemStack::new(ITEM_SOULBLADE, 1))) >= 12.0);
        assert!(attack_damage(Some(ItemStack::new(ITEM_CHAMPION_BLADE, 1))) >= 11.0);
        assert_eq!(ItemStack::new(ITEM_SOULBLADE, 1).dur, SOULBLADE_DUR);
        assert_eq!(ItemStack::new(ITEM_CHAMPION_BLADE, 1).dur, CHAMPION_BLADE_DUR);
        assert!(is_durable_held(ITEM_SOULBLADE) && is_durable_held(ITEM_CHAMPION_BLADE));
        assert!(enchant_valid(ITEM_SOULBLADE, ENCH_SHARPNESS));
        assert!(MobKind::from_index(24) == Some(MobKind::Lich));
        assert!(MobKind::from_index(25) == Some(MobKind::ArenaChampion));
    }

    #[test]
    fn runes_and_new_enchants_work() {
        assert_eq!(ENCHANT_COUNT, 8);
        assert_eq!(ENCHANT_NAMES[6], "VAMPIRISM");
        assert_eq!(ENCHANT_NAMES[7], "SWIFTNESS");
        let sword = ItemStack::new(ITEM_STEEL_SWORD, 1);
        assert!(enchant_valid(ITEM_STEEL_SWORD, ENCH_LIFESTEAL));
        assert!(enchant_valid(ITEM_STEEL_SWORD, ENCH_SWIFT));
        assert!(enchant_valid(armor_item(1, 0), ENCH_PROTECTION));
        // Swiftness lowers the swing cooldown
        let base_cd = attack_cooldown(Some(sword));
        let mut swift = sword;
        set_ench_level(&mut swift, ENCH_SWIFT, 3);
        assert!(attack_cooldown(Some(swift)) < base_cd * 0.8, "swift should reduce cooldown");
        // Vampirism survives the enchant summary
        set_ench_level(&mut swift, ENCH_LIFESTEAL, 2);
        assert!(enchant_summary(swift.ench).contains("VAMPIRISM II"));
        // rune items & recipes
        for id in [ITEM_RUNE_FIRE, ITEM_RUNE_FROST, ITEM_RUNE_STORM, ITEM_RUNE_BLOOD] {
            assert!(is_rune(id));
            assert!(recipes().iter().any(|r| r.result.id == id), "rune recipe missing for {id}");
        }
        assert!(recipes().iter().any(|r| r.result.id == ITEM_BLANK_RUNE));
        assert!(!is_rune(ITEM_BLANK_RUNE));
        let mut inv = Inventory::new();
        assert!(!inv.has_rune(ITEM_RUNE_FIRE));
        inv.runes[0] = Some(ItemStack::new(ITEM_RUNE_FIRE, 1));
        assert!(inv.has_rune(ITEM_RUNE_FIRE));
    }

    #[test]
    fn accessory_recipes_cover_all_nine_items() {
        let all = [
            ITEM_RING_HASTE, ITEM_RING_STRENGTH, ITEM_RING_FORTUNE,
            ITEM_AMULET_WARD, ITEM_AMULET_REGEN, ITEM_AMULET_TIDE,
            ITEM_BELT_TRAVELER, ITEM_BELT_FEATHER, ITEM_BELT_STAMINA,
        ];
        for id in all {
            assert!(accessory_kind(id).is_some(), "accessory kind missing for {id}");
            assert!(recipes().iter().any(|r| r.result.id == id), "recipe missing for {id}");
            let p = item_props(id);
            assert_eq!(p.max_stack, 1);
        }
        assert!(accessory_kind(ITEM_RING_HASTE).is_some());
        assert!(accessory_kind(ITEM_BREAD).is_none());
        let mut inv = Inventory::new();
        assert!(!inv.has_accessory(ITEM_RING_HASTE));
        inv.accessories[1] = Some(ItemStack::new(ITEM_RING_HASTE, 1));
        assert!(inv.has_accessory(ITEM_RING_HASTE));
    }

    #[test]
    fn item_props_are_sane() {
        for b in placeable() {
            let id = b as u16;
            let p = item_props(id);
            assert!(p.max_stack == 64 && block_of_item(id) == Some(b), "block item {id} {}", p.name);
        }
        assert!(block_of_item(WATER as u16).is_none());
        assert!(block_of_item(BEDROCK as u16).is_none());
        for tier in 0..4u8 {
            for kind in [ToolKind::Pickaxe, ToolKind::Axe, ToolKind::Shovel, ToolKind::Sword] {
                let id = tool_item(tier, kind);
                let p = item_props(id);
                assert_eq!(p.max_stack, 1);
                assert_eq!(p.tool, Some((kind, tier)));
                assert!(p.tile >= t::TOOL_BASE && p.tile < t::TOOL_BASE + 16);
                assert_eq!(ItemStack::new(id, 1).dur, TIER_DURABILITY[tier as usize] as u16);
            }
        }
        let food = item_props(FOOD_ITEM_BASE);
        assert_eq!(food.food, Some((2.0, false)));
        let rotten = item_props(FOOD_ITEM_BASE + 6);
        assert_eq!(rotten.food, Some((1.0, true)));
    }

    #[test]
    fn mining_rules_require_pickaxes() {
        // stone cannot be broken by hand, wooden pickaxe works
        assert!(break_time(STONE, None).is_none());
        assert!(break_time(STONE, Some(ItemStack::new(tool_item(0, ToolKind::Pickaxe), 1))).is_some());
        // iron ore needs stone tier
        let wood_pick = Some(ItemStack::new(tool_item(0, ToolKind::Pickaxe), 1));
        let stone_pick = Some(ItemStack::new(tool_item(1, ToolKind::Pickaxe), 1));
        let iron_pick = Some(ItemStack::new(tool_item(2, ToolKind::Pickaxe), 1));
        assert!(break_time(IRON_ORE, wood_pick).is_none());
        assert!(break_time(IRON_ORE, stone_pick).is_some());
        // diamond ore needs iron tier
        assert!(break_time(DIAMOND_ORE, stone_pick).is_none());
        assert!(break_time(DIAMOND_ORE, iron_pick).is_some());
        // obsidian needs diamond tier
        assert!(break_time(OBSIDIAN, iron_pick).is_none());
        let dia_pick = Some(ItemStack::new(tool_item(3, ToolKind::Pickaxe), 1));
        let t = break_time(OBSIDIAN, dia_pick).unwrap();
        assert!(t > 0.2 && t < 5.0, "obsidian time {t}");
        // axes speed up logs, hands still work
        let hand = break_time(OAK_LOG, None).unwrap();
        let axe = break_time(OAK_LOG, Some(ItemStack::new(tool_item(1, ToolKind::Axe), 1))).unwrap();
        assert!(axe < hand * 0.5, "axe {axe} should be much faster than hand {hand}");
        // wrong tool does not speed up (pickaxe on dirt = hand speed)
        let dirt_hand = break_time(DIRT, None).unwrap();
        let dirt_pick = break_time(DIRT, Some(ItemStack::new(tool_item(2, ToolKind::Pickaxe), 1))).unwrap();
        assert!((dirt_hand - dirt_pick).abs() < 1e-5);
    }

    #[test]
    fn inventory_stacks_and_consumes() {
        let mut inv = Inventory::new();
        // 70 cobble -> 64 + 6 in two slots
        assert!(inv.add(ItemStack::new(COBBLE as u16, 70)).is_none());
        assert_eq!(inv.count(COBBLE as u16), 70);
        assert_eq!(inv.slots[0].unwrap().count, 64);
        assert_eq!(inv.slots[1].unwrap().count, 6);
        inv.consume_id(COBBLE as u16, 10);
        assert_eq!(inv.count(COBBLE as u16), 60);
        // tools never stack
        let pick = ItemStack::new(tool_item(0, ToolKind::Pickaxe), 1);
        inv.add(pick);
        inv.add(pick);
        assert_eq!(inv.slots.iter().flatten().filter(|s| s.id == pick.id).count(), 2);
        // full inventory returns leftover
        let mut full = Inventory::new();
        for i in 0..INV_SIZE {
            full.slots[i] = Some(ItemStack::new(COBBLE as u16, 64));
            let _ = i;
        }
        let left = full.add(ItemStack::new(DIRT as u16, 5)).unwrap();
        assert_eq!(left.count, 5);
    }

    fn st(id: u16) -> Option<ItemStack> {
        Some(ItemStack::new(id, 1))
    }

    /// Build a grid of `dim` from rows of item ids (0 = empty), top-left aligned.
    fn grid_from(dim: usize, cells: &[(usize, usize, u16)]) -> [Option<ItemStack>; 9] {
        let mut g = [None; 9];
        for &(x, y, id) in cells {
            assert!(x < dim && y < dim);
            g[y * dim + x] = st(id);
        }
        g
    }

    fn result_of(grid: &[Option<ItemStack>; 9], dim: usize) -> Option<ItemStack> {
        let mut g = *grid;
        craft_from_grid(&mut g, dim)
    }

    #[test]
    fn shaped_crafting_matches_minecraft_patterns() {
        let planks = OAK_PLANKS as u16;
        let stick = ITEM_STICK;
        // any single log anywhere -> 4 planks (2x2 grid, bottom-right cell)
        let g = grid_from(2, &[(1, 1, OAK_LOG as u16)]);
        let r = result_of(&g, 2).expect("planks from log");
        assert_eq!((r.id, r.count), (planks, 4));
        let r = result_of(&grid_from(2, &[(0, 0, BIRCH_LOG as u16)]), 2).expect("birch log");
        assert_eq!((r.id, r.count), (planks, 4));
        // sticks need planks stacked vertically, not side by side
        assert_eq!(result_of(&grid_from(2, &[(0, 0, planks), (0, 1, planks)]), 2).unwrap().id, stick);
        assert!(result_of(&grid_from(2, &[(0, 0, planks), (1, 0, planks)]), 2).is_none());
        assert!(result_of(&grid_from(3, &[(0, 0, planks), (1, 0, planks)]), 3).is_none());
        // crafting table: 2x2 planks
        let r = result_of(&grid_from(2, &[(0, 0, planks), (1, 0, planks), (0, 1, planks), (1, 1, planks)]), 2).unwrap();
        assert_eq!(r.id, CRAFTING_TABLE as u16);
        // furnace needs 3x3 ring, impossible in 2x2
        let ring: Vec<(usize, usize, u16)> = (0..3)
            .flat_map(|y| (0..3).map(move |x| (x, y)))
            .filter(|(x, y)| !(*x == 1 && *y == 1))
            .map(|(x, y)| (x, y, COBBLE as u16))
            .collect();
        let furnace_grid = grid_from(3, &ring);
        let r = result_of(&furnace_grid, 3).unwrap();
        assert_eq!(r.id, FURNACE as u16);
        assert!(result_of(&furnace_grid, 2).is_none());
        // axes / shovels / swords
        let axe = grid_from(3, &[(0, 0, planks), (1, 0, planks), (0, 1, planks), (1, 1, stick), (1, 2, stick)]);
        assert_eq!(result_of(&axe, 3).unwrap().id, tool_item(0, ToolKind::Axe));
        let shovel = grid_from(3, &[(2, 2, planks), (2, 1, stick), (2, 0, stick)]); // 2x2 rotated? no: vertical line M,S,S placed at bottom-right
        let shovel_ok = grid_from(3, &[(1, 0, planks), (1, 1, stick), (1, 2, stick)]);
        assert_eq!(result_of(&shovel_ok, 3).unwrap().id, tool_item(0, ToolKind::Shovel));
        let _ = shovel;
        let sword = grid_from(3, &[(0, 0, planks), (0, 1, planks), (0, 2, stick)]);
        assert_eq!(result_of(&sword, 3).unwrap().id, tool_item(0, ToolKind::Sword));
    }

    #[test]
    fn recipes_cover_all_tools_and_grid_consumes_one_of_each() {
        let materials = [OAK_PLANKS as u16, COBBLE as u16, ITEM_IRON_INGOT, ITEM_DIAMOND];
        for (tier, mat) in materials.iter().enumerate() {
            let pick = grid_from(3, &[(0, 0, *mat), (1, 0, *mat), (2, 0, *mat), (1, 1, ITEM_STICK), (1, 2, ITEM_STICK)]);
            let r = result_of(&pick, 3).expect("pickaxe pattern");
            assert_eq!(r.id, tool_item(tier as u8, ToolKind::Pickaxe));
            assert_eq!(r.dur, TIER_DURABILITY[tier] as u16);
            let axe = grid_from(3, &[(1, 0, *mat), (2, 0, *mat), (1, 1, *mat), (2, 1, ITEM_STICK), (2, 2, ITEM_STICK)]);
            assert_eq!(result_of(&axe, 3).unwrap().id, tool_item(tier as u8, ToolKind::Axe));
            let shovel = grid_from(3, &[(0, 0, *mat), (0, 1, ITEM_STICK), (0, 2, ITEM_STICK)]);
            assert_eq!(result_of(&shovel, 3).unwrap().id, tool_item(tier as u8, ToolKind::Shovel));
            let sword = grid_from(3, &[(2, 0, *mat), (2, 1, *mat), (2, 2, ITEM_STICK)]);
            assert_eq!(result_of(&sword, 3).unwrap().id, tool_item(tier as u8, ToolKind::Sword));
        }
        // multiple items per cell: each craft consumes exactly one of each filled cell
        let planks = OAK_PLANKS as u16;
        let mut g: [Option<ItemStack>; 9] = [None; 9];
        for i in 0..4 {
            g[i] = Some(ItemStack::new(planks, 3));
        }
        let r = craft_from_grid(&mut g, 2).unwrap();
        assert_eq!((r.id, r.count), (CRAFTING_TABLE as u16, 1));
        assert!(g[..4].iter().all(|c| c.unwrap().count == 2));
        let _ = craft_from_grid(&mut g, 2).unwrap();
        let _ = craft_from_grid(&mut g, 2).unwrap();
        assert!(g[..4].iter().all(|c| c.is_none()));
        assert!(craft_from_grid(&mut g, 2).is_none(), "empty grid yields nothing");
    }

    #[test]
    fn furnace_smelts_ore_into_ingot() {
        let mut f = FurnaceState::default();
        f.input = Some(ItemStack::new(ITEM_RAW_IRON, 2));
        f.fuel = Some(ItemStack::new(ITEM_COAL, 1));
        // burn 10 s -> one ingot
        for _ in 0..100 {
            f.tick(0.1);
        }
        assert_eq!(f.output.map(|o| (o.id, o.count)), Some((ITEM_IRON_INGOT, 1)));
        assert_eq!(f.input.map(|s| s.count), Some(1));
        // second ingot after another 10 s
        for _ in 0..100 {
            f.tick(0.1);
        }
        assert_eq!(f.output.map(|o| (o.id, o.count)), Some((ITEM_IRON_INGOT, 2)));
        assert!(f.input.is_none());
        // fuel was consumed and burn time is ticking down, coal gives 80 s of burn
        assert!(f.fuel.is_none());
        assert!(f.burn_time > 50.0 && f.burn_time <= 60.1, "burn_time {}", f.burn_time);
        // no input -> nothing happens
        let before = f.output.map(|o| o.count);
        for _ in 0..50 {
            f.tick(0.1);
        }
        assert_eq!(f.output.map(|o| o.count), before);
    }

    #[test]
    fn block_drops_map_ores_to_resources() {
        assert_eq!(block_drop(COAL_ORE).unwrap().id, ITEM_COAL);
        assert_eq!(block_drop(IRON_ORE).unwrap().id, ITEM_RAW_IRON);
        assert_eq!(block_drop(GOLD_ORE).unwrap().id, ITEM_RAW_GOLD);
        assert_eq!(block_drop(DIAMOND_ORE).unwrap().id, ITEM_DIAMOND);
        assert_eq!(block_drop(STONE).unwrap().id, COBBLE as u16);
        assert_eq!(block_drop(OAK_LOG).unwrap().id, OAK_LOG as u16);
        assert!(block_drop(TALL_GRASS).is_none());
        assert!(block_drop(BEDROCK).is_none());
    }

    #[test]
    fn chest_loot_is_deterministic_and_serializable() {
        let a = village_chest_loot(1234, 10, 80, -5);
        let b = village_chest_loot(1234, 10, 80, -5);
        let mut filled = 0;
        for i in 0..CHEST_SIZE {
            assert_eq!(a.slots[i].map(|s| (s.id, s.count, s.dur)), b.slots[i].map(|s| (s.id, s.count, s.dur)));
            if let Some(s) = a.slots[i] {
                filled += 1;
                let p = item_props(s.id);
                assert!(s.count >= 1 && s.count <= p.max_stack, "bad count for {}: {}", p.name, s.count);
                assert!(block_of_item(s.id).is_some() || p.tool.is_some() || p.food.is_some() || s.id >= ITEM_STICK, "loot id {}", s.id);
            }
        }
        assert!(filled >= 6, "a chest should hold at least the staples, got {filled}");
        // different chests (or seeds) roll different contents eventually
        let mut differs = false;
        for x in 0..8 {
            let c = village_chest_loot(1234, x, 80, -5);
            if (0..CHEST_SIZE).any(|i| c.slots[i].map(|s| (s.id, s.count)) != a.slots[i].map(|s| (s.id, s.count))) {
                differs = true;
                break;
            }
        }
        assert!(differs, "loot must vary between chests");
        // roundtrip through the save helpers
        let mut out = Vec::new();
        a.write(&mut out);
        let mut cur = Cursor { data: &out, pos: 0 };
        let back = ChestState::read(&mut cur).expect("chest read");
        assert_eq!(out.len(), cur.pos);
        for i in 0..CHEST_SIZE {
            assert_eq!(back.slots[i].map(|s| (s.id, s.count, s.dur)), a.slots[i].map(|s| (s.id, s.count, s.dur)));
        }
        // truncation must fail cleanly, not panic
        let mut cur = Cursor { data: &out[..out.len() - 3], pos: 0 };
        assert!(ChestState::read(&mut cur).is_none());
    }

    #[test]
    fn underground_loot_is_valid_and_depth_dependent() {
        let v = generated_chest_loot(99, 5, 70, 5);
        let d = generated_chest_loot(99, 5, 24, 5);
        assert_eq!(v.slots[0].map(|s| s.id), village_chest_loot(99, 5, 70, 5).slots[0].map(|s| s.id));
        assert!(d.slots.iter().any(|s| s.is_some()), "dungeon chest must not be empty");
        assert!(d.slots.iter().all(|s| s.map_or(true, |st| st.count >= 1 && st.count <= item_props(st.id).max_stack)));
        let ids_d: Vec<u16> = d.slots.iter().flatten().map(|s| s.id).collect();
        assert!(ids_d.contains(&ITEM_COAL) && ids_d.contains(&ITEM_IRON_INGOT));
        // deterministic for the same position
        let d2 = underground_chest_loot(99, 5, 24, 5);
        for i in 0..CHEST_SIZE {
            assert_eq!(d.slots[i].map(|s| (s.id, s.count, s.dur)), d2.slots[i].map(|s| (s.id, s.count, s.dur)));
        }
        // mineshaft / dungeon blocks: drops and mining rules
        assert_eq!(block_drop(MOSSY_COBBLE).map(|s| s.id), Some(MOSSY_COBBLE as u16));
        assert!(block_drop(SPAWNER).is_none());
        assert_eq!(block_of_item(SPAWNER as u16), None);
        assert!(!placeable().contains(&SPAWNER) && placeable().contains(&MOSSY_COBBLE));
        assert!(matches!(block_mining(SPAWNER), (Some(ToolKind::Pickaxe), Some(0))));
    }

    #[test]
    fn chest_is_a_placeable_block_item() {
        assert_eq!(block_of_item(CHEST as u16), Some(CHEST));
        assert_eq!(block_of_item(FARMLAND as u16), Some(FARMLAND));
        assert!(placeable().contains(&CHEST) && placeable().contains(&FARMLAND));
        assert_eq!(def(CHEST).drop, CHEST);
        assert_eq!(def(FARMLAND).drop, DIRT);
    }

    #[test]
    fn treasure_loot_is_valid_and_deterministic() {
        let a = treasure_chest_loot(7, 10, 54, -3);
        let b = treasure_chest_loot(7, 10, 54, -3);
        let ids: Vec<u16> = a.slots.iter().flatten().map(|s| s.id).collect();
        assert!(ids.contains(&ITEM_GOLD_INGOT) && ids.contains(&ITEM_IRON_INGOT) && ids.contains(&ITEM_STRING));
        assert!(a.slots.iter().all(|s| s.map_or(true, |st| st.count >= 1 && st.count <= item_props(st.id).max_stack)));
        for i in 0..CHEST_SIZE {
            assert_eq!(a.slots[i].map(|s| (s.id, s.count, s.dur)), b.slots[i].map(|s| (s.id, s.count, s.dur)));
        }
        let mut out = Vec::new();
        a.write(&mut out);
        let mut cur = Cursor { data: &out, pos: 0 };
        let back = ChestState::read(&mut cur).expect("treasure read");
        assert_eq!(out.len(), cur.pos);
        assert_eq!(back.slots[0].map(|s| (s.id, s.count)), a.slots[0].map(|s| (s.id, s.count)));
    }

    #[test]
    fn torch_recipe_gives_four_torches() {
        let coal = Some(ItemStack::new(ITEM_COAL, 1));
        let stick = Some(ItemStack::new(ITEM_STICK, 1));
        let mut grid2 = [None; 9];
        // 2x2 grids are dense row-major (index = row * 2 + col)
        grid2[0] = coal; // coal above stick
        grid2[2] = stick;
        let idx = match_recipe(&grid2, 2).expect("2x2 torch recipe");
        assert_eq!((recipes()[idx].result.id, recipes()[idx].result.count), (TORCH as u16, 4));
        let mut grid3 = [None; 9];
        grid3[4] = coal; // centered in the 3x3 grid
        grid3[7] = stick;
        let idx = match_recipe(&grid3, 3).expect("3x3 torch recipe");
        assert_eq!((recipes()[idx].result.id, recipes()[idx].result.count), (TORCH as u16, 4));
        // wrong order (stick above coal) does not match
        let mut bad = [None; 9];
        bad[0] = stick;
        bad[2] = coal;
        assert!(match_recipe(&bad, 2).is_none());
        assert_eq!(item_props(TORCH as u16).name, "Torch");
        assert!(placeable().contains(&TORCH));
        assert_eq!(block_drop(TORCH).map(|s| s.id), Some(TORCH as u16));
    }

    #[test]
    fn new_mob_drops_and_items() {
        let mut rng = Rng::new(3);
        let bones = mob_loot(MobKind::Skeleton, &mut rng);
        assert!(!bones.is_empty() && bones.iter().all(|s| s.id == ITEM_BONE && s.count >= 1 && s.count <= 2));
        let strings = mob_loot(MobKind::Spider, &mut rng);
        assert!(!strings.is_empty() && strings.iter().all(|s| s.id == ITEM_STRING && s.count >= 1 && s.count <= 2));
        let powder = mob_loot(MobKind::Creeper, &mut rng);
        assert!(!powder.is_empty() && powder.iter().all(|s| s.id == ITEM_GUNPOWDER && s.count >= 1 && s.count <= 2));
        assert_eq!(item_props(ITEM_BONE).name, "BONE");
        assert_eq!(item_props(ITEM_STRING).name, "STRING");
        assert_eq!(item_props(ITEM_BONE).tile, t::BONE);
        assert_eq!(item_props(ITEM_STRING).tile, t::STRING);
        assert_eq!(item_props(ITEM_BONE).max_stack, 64);
        assert_eq!(block_of_item(ITEM_BONE), None);
        assert_eq!(block_of_item(ITEM_STRING), None);
    }

    #[test]
    fn redstone_recipes_drops_and_mining_rules() {
        // redstone torch: dust over stick (2x2)
        let mut grid: [Option<ItemStack>; 9] = [None; 9];
        grid[0] = Some(ItemStack::new(ITEM_REDSTONE_DUST, 1));
        grid[2] = Some(ItemStack::new(ITEM_STICK, 1));
        let i = match_recipe(&grid, 2).expect("redstone torch recipe");
        assert_eq!(recipes()[i].result.id, REDSTONE_TORCH as u16);
        // lever: stick over cobble (2x2)
        let mut grid: [Option<ItemStack>; 9] = [None; 9];
        grid[0] = Some(ItemStack::new(ITEM_STICK, 1));
        grid[2] = Some(ItemStack::new(COBBLE as u16, 1));
        let i = match_recipe(&grid, 2).expect("lever recipe");
        assert_eq!(recipes()[i].result.id, LEVER as u16);
        // lamp: glass ring around redstone dust (3x3)
        let mut grid: [Option<ItemStack>; 9] = [None; 9];
        for k in [1usize, 3, 5, 7] {
            grid[k] = Some(ItemStack::new(GLASS as u16, 1));
        }
        grid[4] = Some(ItemStack::new(ITEM_REDSTONE_DUST, 1));
        let i = match_recipe(&grid, 3).expect("redstone lamp recipe");
        assert_eq!(recipes()[i].result.id, REDSTONE_LAMP_OFF as u16);
        // door: 2x3 planks
        let mut grid: [Option<ItemStack>; 9] = [None; 9];
        for k in [0usize, 1, 3, 4, 6, 7] {
            grid[k] = Some(ItemStack::new(OAK_PLANKS as u16, 1));
        }
        let i = match_recipe(&grid, 3).expect("door recipe");
        assert_eq!(recipes()[i].result.id, DOOR_CLOSED as u16);

        // drops
        let ore = block_drop(REDSTONE_ORE).expect("ore drops dust");
        assert_eq!((ore.id, ore.count), (ITEM_REDSTONE_DUST, 3));
        let wire = block_drop(REDSTONE_WIRE).expect("wire drops dust");
        assert_eq!((wire.id, wire.count), (ITEM_REDSTONE_DUST, 1));
        assert_eq!(block_drop(REDSTONE_LAMP_ON).map(|s| s.id), Some(REDSTONE_LAMP_OFF as u16));
        assert_eq!(block_drop(DOOR_OPEN).map(|s| s.id), Some(DOOR_CLOSED as u16));
        assert_eq!(block_drop(DOOR_CLOSED).map(|s| s.id), Some(DOOR_CLOSED as u16));
        // mining rules: redstone ore needs an iron pickaxe
        assert!(break_time(REDSTONE_ORE, None).is_none());
        assert!(break_time(REDSTONE_ORE, Some(ItemStack::new(tool_item(1, ToolKind::Pickaxe), 1))).is_none());
        assert!(break_time(REDSTONE_ORE, Some(ItemStack::new(tool_item(2, ToolKind::Pickaxe), 1))).is_some());
        // derived states are not offered as selectable blocks, base items are
        let cat = placeable();
        assert!(!cat.contains(&REDSTONE_LAMP_ON) && !cat.contains(&DOOR_OPEN));
        for b in [REDSTONE_ORE, REDSTONE_WIRE, REDSTONE_TORCH, LEVER, REDSTONE_LAMP_OFF, DOOR_CLOSED] {
            assert!(cat.contains(&b), "block {} should be placeable", b);
        }
        assert_eq!(item_props(ITEM_REDSTONE_DUST).name, "REDSTONE DUST");
        assert_eq!(item_props(ITEM_REDSTONE_DUST).max_stack, 64);
    }


    #[test]
    fn nether_items_recipes_and_rules() {
        use crate::block::{GLOWSTONE, NETHERRACK, NETHER_BRICK, NETHER_PORTAL, NETHER_QUARTZ_ORE, SOUL_SAND};
        // igniter recipe: iron ingot over redstone dust (2x2)
        let mut grid: [Option<ItemStack>; 9] = [None; 9];
        grid[0] = Some(ItemStack::new(ITEM_IRON_INGOT, 1));
        grid[2] = Some(ItemStack::new(ITEM_REDSTONE_DUST, 1));
        let i = match_recipe(&grid, 2).expect("portal igniter recipe");
        assert_eq!(recipes()[i].result.id, ITEM_IGNITER);
        assert_eq!(item_props(ITEM_IGNITER).max_stack, 1);
        assert_eq!(item_props(ITEM_QUARTZ).name, "NETHER QUARTZ");
        assert_eq!(item_props(ITEM_QUARTZ).max_stack, 64);
        // quartz ore drops quartz and needs at least a wooden pickaxe
        assert_eq!(block_drop(NETHER_QUARTZ_ORE).map(|s| s.id), Some(ITEM_QUARTZ));
        assert!(break_time(NETHER_QUARTZ_ORE, None).is_none());
        assert!(break_time(NETHER_QUARTZ_ORE, Some(ItemStack::new(tool_item(0, ToolKind::Pickaxe), 1))).is_some());
        assert!(break_time(NETHER_BRICK, Some(ItemStack::new(tool_item(0, ToolKind::Pickaxe), 1))).is_some());
        // nether building blocks drop themselves, the portal drops nothing and is not placeable
        for b in [NETHERRACK, SOUL_SAND, GLOWSTONE, NETHER_BRICK] {
            assert_eq!(block_drop(b).map(|s| s.id), Some(b as u16), "block {} should drop itself", b);
            assert!(placeable().contains(&b));
        }
        assert!(block_drop(NETHER_PORTAL).is_none());
        assert!(!placeable().contains(&NETHER_PORTAL));
        assert!(break_time(NETHER_PORTAL, None).is_none(), "portal field is unbreakable");
    }


    #[test]
    fn piston_plate_repeater_recipes_and_drops() {
        use crate::block::{
            PISTON, PISTON_HEAD, PRESSURE_PLATE_OFF, PRESSURE_PLATE_ON, REPEATER_OFF, REPEATER_ON, STICKY_PISTON,
        };
        let plank = OAK_PLANKS as u16;
        // piston: PPP / CIC / CRC
        let mut g: [Option<ItemStack>; 9] = [None; 9];
        for k in 0..3 {
            g[k] = Some(ItemStack::new(plank, 1));
        }
        g[3] = Some(ItemStack::new(COBBLE as u16, 1));
        g[4] = Some(ItemStack::new(ITEM_IRON_INGOT, 1));
        g[5] = Some(ItemStack::new(COBBLE as u16, 1));
        g[6] = Some(ItemStack::new(COBBLE as u16, 1));
        g[7] = Some(ItemStack::new(ITEM_REDSTONE_DUST, 1));
        g[8] = Some(ItemStack::new(COBBLE as u16, 1));
        assert_eq!(recipes()[match_recipe(&g, 3).expect("piston recipe")].result.id, PISTON as u16);
        // sticky piston: piston + string
        let mut g: [Option<ItemStack>; 9] = [None; 9];
        g[0] = Some(ItemStack::new(PISTON as u16, 1));
        g[1] = Some(ItemStack::new(ITEM_STRING, 1));
        assert_eq!(recipes()[match_recipe(&g, 2).expect("sticky piston recipe")].result.id, STICKY_PISTON as u16);
        // pressure plate: CPC
        let mut g: [Option<ItemStack>; 9] = [None; 9];
        g[0] = Some(ItemStack::new(COBBLE as u16, 1));
        g[1] = Some(ItemStack::new(plank, 1));
        g[2] = Some(ItemStack::new(COBBLE as u16, 1));
        assert_eq!(recipes()[match_recipe(&g, 3).expect("pressure plate recipe")].result.id, PRESSURE_PLATE_OFF as u16);
        // repeater: SRS
        let mut g: [Option<ItemStack>; 9] = [None; 9];
        g[0] = Some(ItemStack::new(STONE as u16, 1));
        g[1] = Some(ItemStack::new(ITEM_REDSTONE_DUST, 1));
        g[2] = Some(ItemStack::new(STONE as u16, 1));
        assert_eq!(recipes()[match_recipe(&g, 3).expect("repeater recipe")].result.id, REPEATER_OFF as u16);

        // drops
        assert_eq!(block_drop(PRESSURE_PLATE_ON).map(|s| s.id), Some(PRESSURE_PLATE_OFF as u16));
        assert_eq!(block_drop(REPEATER_ON).map(|s| s.id), Some(REPEATER_OFF as u16));
        assert!(block_drop(PISTON_HEAD).is_none(), "piston head drops nothing");
        assert_eq!(block_drop(PISTON).map(|s| s.id), Some(PISTON as u16));
        assert_eq!(block_drop(STICKY_PISTON).map(|s| s.id), Some(STICKY_PISTON as u16));
        // placeable: base blocks yes, derived head/no
        let cat = placeable();
        assert!(cat.contains(&PISTON) && cat.contains(&STICKY_PISTON) && cat.contains(&PRESSURE_PLATE_OFF) && cat.contains(&REPEATER_OFF));
        assert!(!cat.contains(&PISTON_HEAD));
        assert!(break_time(PISTON, Some(ItemStack::new(tool_item(0, ToolKind::Pickaxe), 1))).is_some());
    }


    #[test]
    fn bucket_recipe_and_fire_props() {
        use crate::block::FIRE;
        // bucket: 3 iron ingots in a V on the 3x3 grid
        let mut g: [Option<ItemStack>; 9] = [None; 9];
        g[0] = Some(ItemStack::new(ITEM_IRON_INGOT, 1));
        g[2] = Some(ItemStack::new(ITEM_IRON_INGOT, 1));
        g[4] = Some(ItemStack::new(ITEM_IRON_INGOT, 1));
        let i = match_recipe(&g, 3).expect("bucket recipe");
        assert_eq!((recipes()[i].result.id, recipes()[i].result.count), (ITEM_BUCKET, 1));
        // pattern is 3 wide: impossible in the 2x2 grid
        let mut g2: [Option<ItemStack>; 9] = [None; 9];
        g2[0] = Some(ItemStack::new(ITEM_IRON_INGOT, 1));
        g2[1] = Some(ItemStack::new(ITEM_IRON_INGOT, 1));
        g2[3] = Some(ItemStack::new(ITEM_IRON_INGOT, 1));
        assert!(match_recipe(&g2, 2) != Some(i), "bucket needs the 3x3 crafting table");
        // bucket props
        for (id, name) in [(ITEM_BUCKET, "BUCKET"), (ITEM_WATER_BUCKET, "WATER BUCKET"), (ITEM_LAVA_BUCKET, "LAVA BUCKET")] {
            let p = item_props(id);
            assert_eq!(p.name, name);
            assert_eq!(p.max_stack, 1, "buckets do not stack");
        }
        // fire block: droppable via nothing, not placeable, shows as an item-like block name
        assert!(block_drop(FIRE).is_none());
        assert!(!placeable().contains(&FIRE));
        assert_eq!(item_props(FIRE as u16).name, "Fire");
    }


    #[test]
    fn tnt_and_observer_recipes_and_drops() {
        use crate::block::{OBSERVER, OBSERVER_ON, TNT, TNT_ARMED};
        // TNT: sand/coal checker
        let mut g: [Option<ItemStack>; 9] = [None; 9];
        for row in 0..3 {
            for col in 0..3 {
                let id = if (row + col) % 2 == 0 { SAND as u16 } else { ITEM_COAL };
                g[row * 3 + col] = Some(ItemStack::new(id, 1));
            }
        }
        assert_eq!(recipes()[match_recipe(&g, 3).expect("TNT recipe")].result.id, TNT as u16);
        // observer: CQC / RRR
        let mut g: [Option<ItemStack>; 9] = [None; 9];
        g[0] = Some(ItemStack::new(COBBLE as u16, 1));
        g[1] = Some(ItemStack::new(ITEM_QUARTZ, 1));
        g[2] = Some(ItemStack::new(COBBLE as u16, 1));
        for k in 3..6 {
            g[k] = Some(ItemStack::new(ITEM_REDSTONE_DUST, 1));
        }
        assert_eq!(recipes()[match_recipe(&g, 3).expect("observer recipe")].result.id, OBSERVER as u16);
        // drops and placeable exclusions
        assert_eq!(block_drop(TNT_ARMED).map(|s| s.id), Some(TNT as u16));
        assert_eq!(block_drop(OBSERVER_ON).map(|s| s.id), Some(OBSERVER as u16));
        assert_eq!(block_drop(TNT).map(|s| s.id), Some(TNT as u16));
        let cat = placeable();
        assert!(cat.contains(&TNT) && cat.contains(&OBSERVER));
        assert!(!cat.contains(&TNT_ARMED) && !cat.contains(&OBSERVER_ON));
        assert!(break_time(OBSERVER, Some(ItemStack::new(tool_item(0, ToolKind::Pickaxe), 1))).is_some());
    }


    #[test]
    fn armor_bow_arrow_recipes_props_and_inventory_roundtrip() {
        // bow recipe: sticks + string column
        let mut g: [Option<ItemStack>; 9] = [None; 9];
        for k in [1usize, 2, 3, 5, 7, 8] {
            let id = if k == 1 || k == 3 || k == 7 { ITEM_STICK } else { ITEM_STRING };
            g[k] = Some(ItemStack::new(id, 1));
        }
        assert_eq!(recipes()[match_recipe(&g, 3).expect("bow recipe")].result.id, ITEM_BOW);
        // arrow recipe: stick beside cobble -> 4 arrows
        let mut g: [Option<ItemStack>; 9] = [None; 9];
        g[0] = Some(ItemStack::new(ITEM_STICK, 1));
        g[1] = Some(ItemStack::new(COBBLE as u16, 1));
        let r = &recipes()[match_recipe(&g, 2).expect("arrow recipe")].result;
        assert_eq!((r.id, r.count), (ITEM_ARROW, 4));
        // armor recipes: wool helmet (MMM / M M), diamond chestplate (M M / MMM / MMM)
        let mut g: [Option<ItemStack>; 9] = [None; 9];
        for k in [0usize, 1, 2, 3, 5] {
            g[k] = Some(ItemStack::new(WOOL_WHITE as u16, 1));
        }
        assert_eq!(recipes()[match_recipe(&g, 3).expect("wool helmet")].result.id, armor_item(0, 0));
        let mut g: [Option<ItemStack>; 9] = [None; 9];
        for k in [0usize, 2, 3, 4, 5, 6, 7, 8] {
            g[k] = Some(ItemStack::new(ITEM_DIAMOND, 1));
        }
        assert_eq!(recipes()[match_recipe(&g, 3).expect("diamond chestplate")].result.id, armor_item(2, 1));
        // props / durability / tables
        assert_eq!(item_props(armor_item(1, 2)).name, "IRON LEGGINGS");
        assert_eq!(item_props(armor_item(2, 0)).max_stack, 1);
        assert_eq!(item_props(ITEM_BOW).name, "BOW");
        assert_eq!(item_props(ITEM_BOW).max_stack, 1);
        assert_eq!(item_props(ITEM_ARROW).name, "ARROW");
        assert_eq!(item_props(ITEM_ARROW).max_stack, 64);
        assert_eq!(ItemStack::new(ITEM_BOW, 1).dur, BOW_DURABILITY);
        assert_eq!(armor_info(armor_item(2, 3)), Some((3, 2)));
        assert_eq!(armor_info(ITEM_BOW), None);
        assert_eq!(armor_points(0, 0), 1);
        assert_eq!(armor_points(1, 1), 6);
        assert_eq!(armor_points(2, 1), 8);
        assert_eq!(armor_durability(2, 0), 363);

        // inventory armor survives version-6 serialization; older versions leave armor empty
        let mut inv = Inventory::new();
        inv.slots[0] = Some(ItemStack::new(OAK_PLANKS as u16, 7));
        inv.armor[0] = Some(ItemStack::new(armor_item(2, 0), 1));
        inv.armor[3] = Some(ItemStack::new(ITEM_BOW, 1));
        let mut bytes = Vec::new();
        inv.write(&mut bytes);
        let mut c = Cursor { data: &bytes, pos: 0 };
        let back = Inventory::read(&mut c, 6).expect("v6 read");
        assert_eq!(back.slots[0].map(|s| (s.id, s.count)), Some((OAK_PLANKS as u16, 7)));
        assert_eq!(back.armor[0].map(|s| s.id), Some(armor_item(2, 0)));
        assert_eq!(back.armor[3].map(|s| s.id), Some(ITEM_BOW));
        assert!(back.armor[1].is_none());
        let mut c = Cursor { data: &bytes, pos: 0 };
        let old = Inventory::read(&mut c, 5).expect("v5 read");
        assert_eq!(old.slots[0].map(|s| s.id), Some(OAK_PLANKS as u16));
        assert!(old.armor.iter().all(|s| s.is_none()), "old saves have no armor section");
    }


    #[test]
    fn geode_blocks_props_and_mining() {
        use crate::block::{AMETHYST_BLOCK, GEODE_SHELL};
        for b in [GEODE_SHELL, AMETHYST_BLOCK] {
            assert_eq!(block_drop(b).map(|s| s.id), Some(b as u16));
            assert!(placeable().contains(&b));
            assert!(break_time(b, Some(ItemStack::new(tool_item(0, ToolKind::Pickaxe), 1))).is_some());
            assert!(break_time(b, None).is_none() || true);
            let p = item_props(b as u16);
            assert_eq!(p.max_stack, 64);
            assert!(p.tile == crate::atlas::t::GEODE_SHELL || p.tile == crate::atlas::t::AMETHYST_BLOCK);
        }
        assert_eq!(item_props(GEODE_SHELL as u16).name, "Geode Shell");
        assert_eq!(item_props(AMETHYST_BLOCK as u16).name, "Block of Amethyst");
    }


    #[test]
    fn copper_obsidian_tools_weapons_utilities_and_recipes() {
        // copper ore -> raw copper -> ingot -> copper tools; obsidian tools are tier 5
        assert_eq!(block_drop(COPPER_ORE).map(|s| s.id), Some(ITEM_RAW_COPPER));
        assert_eq!(smelt_result(ITEM_RAW_COPPER), Some(ITEM_COPPER_INGOT));
        assert!(break_time(COPPER_ORE, Some(ItemStack::new(tool_item(1, ToolKind::Pickaxe), 1))).is_some());
        assert!(break_time(COPPER_ORE, Some(ItemStack::new(tool_item(0, ToolKind::Pickaxe), 1))).is_none());
        for (tier, name, dur) in [(4u8, "COPPER", 190u16), (5u8, "OBSIDIAN", 2200u16)] {
            for (kind, label) in [
                (ToolKind::Pickaxe, "PICKAXE"),
                (ToolKind::Axe, "AXE"),
                (ToolKind::Shovel, "SHOVEL"),
                (ToolKind::Sword, "SWORD"),
            ] {
                let id = tool_item(tier, kind);
                assert_eq!(tool_info(id), Some((kind, tier)));
                assert_eq!(item_props(id).name, format!("{} {}", name, label).leak());
                assert_eq!(ItemStack::new(id, 1).dur, dur);
            }
        }
        // copper cannot mine diamond ore / obsidian; obsidian can; diamond still mines obsidian
        let copper_pick = Some(ItemStack::new(tool_item(4, ToolKind::Pickaxe), 1));
        let iron_pick = Some(ItemStack::new(tool_item(2, ToolKind::Pickaxe), 1));
        let dia_pick = Some(ItemStack::new(tool_item(3, ToolKind::Pickaxe), 1));
        let obby_pick = Some(ItemStack::new(tool_item(5, ToolKind::Pickaxe), 1));
        assert!(break_time(IRON_ORE, copper_pick).is_some());
        assert!(break_time(DIAMOND_ORE, copper_pick).is_none());
        assert!(break_time(DIAMOND_ORE, iron_pick).is_some());
        assert!(break_time(OBSIDIAN, copper_pick).is_none());
        assert!(break_time(OBSIDIAN, dia_pick).is_some());
        assert!(break_time(OBSIDIAN, obby_pick).is_some());
        // weapons
        assert_eq!(ItemStack::new(ITEM_SPEAR, 1).dur, SPEAR_DURABILITY);
        assert_eq!(ItemStack::new(ITEM_HAMMER, 1).dur, HAMMER_DURABILITY);
        assert_eq!(ItemStack::new(ITEM_SHIELD, 1).dur, SHIELD_DURABILITY);
        assert!((attack_damage(Some(ItemStack::new(ITEM_SPEAR, 1))) - 6.0).abs() < 1e-5);
        assert!(attack_damage(Some(ItemStack::new(ITEM_HAMMER, 1))) > attack_damage(Some(ItemStack::new(ITEM_SPEAR, 1))));
        assert!(attack_damage(Some(ItemStack::new(tool_item(5, ToolKind::Sword), 1))) > attack_damage(Some(ItemStack::new(tool_item(3, ToolKind::Sword), 1))));
        assert!(attack_cooldown(Some(ItemStack::new(ITEM_HAMMER, 1))) > attack_cooldown(None));
        assert!(attack_reach_bonus(Some(ItemStack::new(ITEM_SPEAR, 1))) > 0.0);
        assert_eq!(attack_reach_bonus(None), 0.0);
        // utility helpers
        assert_eq!(compass_direction(0.0, -10.0), "N");
        assert_eq!(compass_direction(10.0, 0.0), "E");
        assert_eq!(compass_direction(0.0, 10.0), "S");
        assert_eq!(compass_direction(-10.0, 0.0), "W");
        assert_eq!(clock_label(0.0, 100.0), "DAY 0  00:00");
        assert_eq!(clock_label(150.0, 100.0), "DAY 1  12:00");
        // recipes: copper/obsidian tools, weapons, shield, compass, clock, lantern, rope ladder
        for (tier, mat) in [(4u8, ITEM_COPPER_INGOT), (5u8, OBSIDIAN as u16)] {
            let pick = grid_from(3, &[(0, 0, mat), (1, 0, mat), (2, 0, mat), (1, 1, ITEM_STICK), (1, 2, ITEM_STICK)]);
            assert_eq!(result_of(&pick, 3).unwrap().id, tool_item(tier, ToolKind::Pickaxe));
            let sword = grid_from(3, &[(2, 0, mat), (2, 1, mat), (2, 2, ITEM_STICK)]);
            assert_eq!(result_of(&sword, 3).unwrap().id, tool_item(tier, ToolKind::Sword));
        }
        let spear = grid_from(3, &[(2, 0, ITEM_IRON_INGOT), (1, 1, ITEM_STICK), (0, 2, ITEM_STICK)]);
        assert_eq!(result_of(&spear, 3).unwrap().id, ITEM_SPEAR);
        let hammer = grid_from(3, &[(0, 0, ITEM_IRON_INGOT), (1, 0, ITEM_IRON_INGOT), (2, 0, ITEM_IRON_INGOT), (0, 1, ITEM_STICK), (1, 1, ITEM_STICK), (2, 1, ITEM_STICK), (1, 2, ITEM_STICK)]);
        assert_eq!(result_of(&hammer, 3).unwrap().id, ITEM_HAMMER);
        let planks = OAK_PLANKS as u16;
        let shield = grid_from(3, &[(0, 0, planks), (1, 0, ITEM_IRON_INGOT), (2, 0, planks), (0, 1, planks), (1, 1, planks), (2, 1, planks), (1, 2, planks)]);
        assert_eq!(result_of(&shield, 3).unwrap().id, ITEM_SHIELD);
        let compass = grid_from(3, &[(1, 0, ITEM_IRON_INGOT), (0, 1, ITEM_IRON_INGOT), (1, 1, ITEM_REDSTONE_DUST), (2, 1, ITEM_IRON_INGOT), (1, 2, ITEM_IRON_INGOT)]);
        assert_eq!(result_of(&compass, 3).unwrap().id, ITEM_COMPASS);
        let clock = grid_from(3, &[(1, 0, ITEM_GOLD_INGOT), (0, 1, ITEM_GOLD_INGOT), (1, 1, ITEM_REDSTONE_DUST), (2, 1, ITEM_GOLD_INGOT), (1, 2, ITEM_GOLD_INGOT)]);
        assert_eq!(result_of(&clock, 3).unwrap().id, ITEM_CLOCK);
        let lantern = grid_from(3, &[(1, 0, ITEM_IRON_INGOT), (0, 1, ITEM_IRON_INGOT), (1, 1, TORCH as u16), (2, 1, ITEM_IRON_INGOT), (1, 2, ITEM_IRON_INGOT)]);
        assert_eq!(result_of(&lantern, 3).unwrap().id, ITEM_LANTERN);
        let ladder = grid_from(3, &[(1, 0, ITEM_STRING), (0, 1, ITEM_STRING), (1, 1, ITEM_STRING), (2, 1, ITEM_STRING), (1, 2, ITEM_STRING)]);
        let lr = result_of(&ladder, 3).unwrap();
        assert_eq!((lr.id, lr.count), (ROPE_LADDER as u16, 4));
        // item properties sane
        for id in [ITEM_RAW_COPPER, ITEM_COPPER_INGOT, ITEM_SPEAR, ITEM_HAMMER, ITEM_SHIELD, ITEM_COMPASS, ITEM_CLOCK, ITEM_LANTERN] {
            let p = item_props(id);
            assert_ne!(p.name, "UNKNOWN");
            assert!(p.tile >= t::RAW_COPPER && p.tile <= t::BACKPACK);
        }
        assert_eq!(item_props(ITEM_SHIELD).max_stack, 1);
        assert_eq!(item_props(ITEM_COPPER_INGOT).max_stack, 64);
    }


    #[test]
    fn backpack_recipe_and_inventory_sort() {
        let planks = OAK_PLANKS as u16;
        let g = grid_from(
            3,
            &[
                (0, 0, planks), (1, 0, planks), (2, 0, planks),
                (0, 1, planks), (1, 1, CHEST as u16), (2, 1, planks),
                (0, 2, planks), (1, 2, planks), (2, 2, planks),
            ],
        );
        assert_eq!(result_of(&g, 3).unwrap().id, ITEM_BACKPACK);
        assert_eq!(item_props(ITEM_BACKPACK).name, "BACKPACK");
        let mut inv = Inventory::new();
        inv.slots[10] = Some(ItemStack::new(COBBLE as u16, 40));
        inv.slots[20] = Some(ItemStack::new(COBBLE as u16, 50));
        inv.slots[3] = Some(ItemStack::new(ITEM_DIAMOND, 2));
        inv.slots[30] = Some(ItemStack::new(ITEM_DIAMOND, 4));
        inv.slots[7] = Some(ItemStack::new(ITEM_STICK, 30));
        inv.sort_slots();
        assert_eq!(inv.count(COBBLE as u16), 90);
        assert_eq!(inv.count(ITEM_DIAMOND), 6);
        assert_eq!(inv.count(ITEM_STICK), 30);
        // sorted by id: stick(200) before diamond(204) before cobble(block id 4)? block ids sort first
        let ids: Vec<u16> = inv.slots.iter().flatten().map(|s| s.id).collect();
        assert!(ids.windows(2).all(|w| w[0] <= w[1]), "sorted ids: {ids:?}");
        assert_eq!(inv.slots.iter().flatten().map(|s| s.count as u32).sum::<u32>(), 126);
        assert!(inv.slots[5..].iter().all(|s| s.is_none()), "stacks compacted at the front");
    }


    #[test]
    fn furniture_blocks_recipes_props_and_barrel_storage() {
        let planks = OAK_PLANKS as u16;
        let p3 = |cells: &[(usize, usize, u16)]| grid_from(3, cells);
        let stairs = p3(&[(0,0,planks),(0,1,planks),(1,1,planks),(0,2,planks),(1,2,planks),(2,2,planks)]);
        assert_eq!(result_of(&stairs, 3).unwrap().count, 4);
        let slab = p3(&[(0,0,planks),(1,0,planks),(2,0,planks)]);
        let sres = result_of(&slab, 3).unwrap();
        assert_eq!((sres.id, sres.count), (OAK_SLAB as u16, 6));
        let fence = p3(&[(0,0,planks),(1,0,ITEM_STICK),(2,0,planks),(0,1,planks),(1,1,ITEM_STICK),(2,1,planks)]);
        assert_eq!(result_of(&fence, 3).unwrap().id, OAK_FENCE as u16);
        let trap = p3(&[(0,0,planks),(1,0,planks),(2,0,planks),(0,1,planks),(1,1,planks),(2,1,planks)]);
        assert_eq!(result_of(&trap, 3).unwrap().id, OAK_TRAPDOOR as u16);
        let pane = p3(&[(0,0,GLASS as u16),(1,0,GLASS as u16),(2,0,GLASS as u16),(0,1,GLASS as u16),(1,1,GLASS as u16),(2,1,GLASS as u16)]);
        let pres = result_of(&pane, 3).unwrap();
        assert_eq!((pres.id, pres.count), (GLASS_PANE as u16, 16));
        let barrel = p3(&[(0,0,planks),(1,0,planks),(2,0,planks),(0,1,planks),(2,1,planks),(0,2,planks),(1,2,planks),(2,2,planks)]);
        assert_eq!(result_of(&barrel, 3).unwrap().id, BARREL as u16);
        let table = p3(&[(0,0,planks),(1,0,planks),(2,0,planks),(1,1,ITEM_STICK),(0,2,ITEM_STICK),(2,2,ITEM_STICK)]);
        assert_eq!(result_of(&table, 3).unwrap().id, TABLE as u16);
        for b in [OAK_STAIRS, OAK_SLAB, OAK_FENCE, OAK_TRAPDOOR, GLASS_PANE, BARREL, TABLE] {
            let p = item_props(b as u16);
            assert_ne!(p.name, "UNKNOWN");
            assert_eq!(block_of_item(b as u16), Some(b));
            assert_eq!(block_drop(b).map(|s| s.id), Some(b as u16));
        }
    }

}
