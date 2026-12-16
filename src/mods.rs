// Data-driven mods loaded from `mods/`: folders containing mod.json or single *.json files.
// Supports mod items, shaped recipes, mob/chest loot additions, enable/disable, ordering,
// persistence in mods/state.txt and error reporting. Content is rebuilt on startup.

use std::collections::HashMap;
use std::fs;
use std::sync::{Mutex, OnceLock};

use serde::Deserialize;

use crate::block::{self, BlockDef, BlockKind};
use crate::items::{self, Ingredient, ItemProps, ItemStack, Recipe};
use crate::noise::Rng;

pub const MOD_ITEM_BASE: u16 = 400;
pub const MOD_TILE_BASE: u8 = 253;
pub const MAX_MOD_ITEMS: usize = 3;
const STATE_FILE: &str = "state.txt";

#[derive(Clone, Debug)]
pub struct ModEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub enabled: bool,
    pub path: String,
    pub item_count: usize,
    pub block_count: usize,
    pub recipe_count: usize,
    pub loot_count: usize,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
struct ModItemDef {
    mod_id: String,
    key: String,
    full_id: String,
    name: &'static str,
    tile: u8,
    color: [u8; 3],
    max_stack: u8,
    food: Option<f32>,
    damage: f32,
    cooldown: f32,
    reach: f32,
    durability: u16,
}

#[derive(Clone)]
struct ModBlockDef {
    mod_id: String,
    key: String,
    full_id: String,
    def: &'static BlockDef,
    color: [u8; 3],
}

#[derive(Clone)]
struct ModRecipeDef {
    result: ItemStack,
    pattern: &'static [&'static str],
    key: &'static [(char, Ingredient)],
}

#[derive(Clone)]
struct ModLootDef {
    target: String,
    item: u16,
    min: u8,
    max: u8,
    chance: f32,
}

struct ModState {
    dir: String,
    entries: Vec<ModEntry>,
    items: Vec<ModItemDef>,
    blocks: Vec<ModBlockDef>,
    recipes: Vec<ModRecipeDef>,
    loot: Vec<ModLootDef>,
    /// 16x16 RGBA texture overrides for atlas tiles (imported from resource packs)
    textures: Vec<(u8, [u8; 1024])>,
}

impl ModState {
    fn empty() -> Self {
        Self { dir: String::new(), entries: Vec::new(), items: Vec::new(), blocks: Vec::new(), recipes: Vec::new(), loot: Vec::new(), textures: Vec::new() }
    }
}

static STATE: OnceLock<Mutex<ModState>> = OnceLock::new();

fn state() -> &'static Mutex<ModState> {
    STATE.get_or_init(|| Mutex::new(ModState::empty()))
}

#[derive(Deserialize, Clone, Default)]
struct Manifest {
    id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    items: Vec<ItemSpec>,
    #[serde(default)]
    blocks: Vec<BlockSpec>,
    #[serde(default)]
    recipes: Vec<RecipeSpec>,
    #[serde(default)]
    loot: Vec<LootSpec>,
}

#[derive(Deserialize, Clone)]
struct ItemSpec {
    id: String,
    name: String,
    color: [u8; 3],
    #[serde(default = "default_stack")]
    max_stack: u8,
    #[serde(default)]
    food: Option<f32>,
    #[serde(default)]
    damage: f32,
    #[serde(default)]
    cooldown: f32,
    #[serde(default)]
    reach: f32,
    #[serde(default)]
    durability: u16,
}

#[derive(Deserialize, Clone)]
struct BlockSpec {
    id: String,
    name: String,
    color: [u8; 3],
    #[serde(default = "default_hardness")]
    hardness: f32,
    #[serde(default = "default_true")]
    solid: bool,
    #[serde(default = "default_true")]
    opaque: bool,
    #[serde(default)]
    light: u8,
}

fn default_hardness() -> f32 { 1.5 }
fn default_true() -> bool { true }

#[derive(Deserialize, Clone)]
struct RecipeSpec {
    result: String,
    #[serde(default = "default_one")]
    count: u8,
    pattern: Vec<String>,
    key: HashMap<String, String>,
}

#[derive(Deserialize, Clone)]
struct LootSpec {
    item: String,
    #[serde(default = "default_one")]
    min: u8,
    #[serde(default = "default_one")]
    max: u8,
    #[serde(default = "default_chance")]
    chance: f32,
    #[serde(default = "default_target")]
    target: String,
}

fn default_stack() -> u8 { 64 }
fn default_one() -> u8 { 1 }
fn default_chance() -> f32 { 1.0 }
fn default_target() -> String { "chest".to_string() }

pub fn default_dir() -> String {
    std::env::var("MCR_MODS_DIR").unwrap_or_else(|_| "mods".to_string())
}

/// Startup loader (uses MCR_MODS_DIR or ./mods).
pub fn init() {
    load_from_dir(&default_dir());
}

fn sanitize_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 40 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn norm(name: &str) -> String {
    name.trim().to_ascii_lowercase().replace([' ', '-'], "_")
}

fn vanilla_item(name: &str) -> Option<u16> {
    let n = norm(name);
    let direct = match n.as_str() {
        "stick" => Some(items::ITEM_STICK),
        "coal" => Some(items::ITEM_COAL),
        "iron_ingot" => Some(items::ITEM_IRON_INGOT),
        "gold_ingot" => Some(items::ITEM_GOLD_INGOT),
        "copper_ingot" => Some(items::ITEM_COPPER_INGOT),
        "diamond" => Some(items::ITEM_DIAMOND),
        "raw_iron" => Some(items::ITEM_RAW_IRON),
        "raw_gold" => Some(items::ITEM_RAW_GOLD),
        "raw_copper" => Some(items::ITEM_RAW_COPPER),
        "bone" => Some(items::ITEM_BONE),
        "string" => Some(items::ITEM_STRING),
        "redstone" | "redstone_dust" => Some(items::ITEM_REDSTONE_DUST),
        "quartz" => Some(items::ITEM_QUARTZ),
        "bow" => Some(items::ITEM_BOW),
        "arrow" => Some(items::ITEM_ARROW),
        "torch" => Some(block::TORCH as u16),
        "planks" | "oak_planks" => Some(block::OAK_PLANKS as u16),
        "cobble" | "cobblestone" => Some(block::COBBLE as u16),
        "glass" => Some(block::GLASS as u16),
        "stone" => Some(block::STONE as u16),
        "dirt" => Some(block::DIRT as u16),
        "sand" => Some(block::SAND as u16),
        "obsidian" => Some(block::OBSIDIAN as u16),
        "glowstone" => Some(block::GLOWSTONE as u16),
        "log" | "oak_log" => Some(block::OAK_LOG as u16),
        "copper_ore" => Some(block::COPPER_ORE as u16),
        "grass" | "grass_block" => Some(block::GRASS as u16),
        "snow" | "snow_block" => Some(block::SNOW as u16),
        "ice" => Some(block::ICE as u16),
        "sandstone" => Some(block::SANDSTONE as u16),
        "gravel" => Some(block::GRAVEL as u16),
        "stone_bricks" => Some(block::STONE_BRICKS as u16),
        "bricks" | "brick" => Some(block::BRICKS as u16),
        "crafting_table" => Some(block::CRAFTING_TABLE as u16),
        "furnace" => Some(block::FURNACE as u16),
        "chest" => Some(block::CHEST as u16),
        "bookshelf" => Some(block::BOOKSHELF as u16),
        "coal_ore" => Some(block::COAL_ORE as u16),
        "iron_ore" => Some(block::IRON_ORE as u16),
        "gold_ore" => Some(block::GOLD_ORE as u16),
        "diamond_ore" => Some(block::DIAMOND_ORE as u16),
        "redstone_ore" => Some(block::REDSTONE_ORE as u16),
        "birch_planks" | "spruce_planks" | "jungle_planks" | "acacia_planks" | "dark_oak_planks" => Some(block::OAK_PLANKS as u16),
        "oak_leaves" => Some(block::OAK_LEAVES as u16),
        "birch_leaves" => Some(block::BIRCH_LEAVES as u16),
        "birch_log" => Some(block::BIRCH_LOG as u16),
        "jungle_log" => Some(block::JUNGLE_LOG as u16),
        "gold_block" => Some(block::GOLD_BLOCK as u16),
        "bucket" => Some(items::ITEM_BUCKET),
        "water_bucket" => Some(items::ITEM_WATER_BUCKET),
        "lava_bucket" => Some(items::ITEM_LAVA_BUCKET),
        "bread" => Some(items::ITEM_BREAD),
        "wheat" => Some(items::ITEM_WHEAT),
        "cookie" => Some(items::ITEM_COOKIE),
        "cake" => Some(items::ITEM_CAKE),
        "diorite" | "andesite" | "granite" | "deepslate" | "tuff" => Some(block::COBBLE as u16),
        "white_wool" | "wool" => Some(block::WOOL_WHITE as u16),
        _ => None,
    };
    if direct.is_some() {
        return direct;
    }
    for b in 1..block::BLOCK_COUNT as u8 {
        if norm(block::def(b).name) == n {
            return Some(b as u16);
        }
    }
    mc_tool_armor(&n)
}

fn mc_tool_armor(n: &str) -> Option<u16> {
    let (mat, kind) = n.rsplit_once('_')?;
    let tool = match kind {
        "pickaxe" => Some(items::ToolKind::Pickaxe),
        "axe" => Some(items::ToolKind::Axe),
        "shovel" => Some(items::ToolKind::Shovel),
        "sword" => Some(items::ToolKind::Sword),
        _ => None,
    };
    if let Some(k) = tool {
        let tier = match mat {
            "wooden" | "wood" => Some(0),
            "stone" => Some(1),
            "iron" => Some(2),
            "golden" | "gold" => Some(2),
            "diamond" => Some(3),
            "copper" => Some(4),
            "netherite" => Some(5),
            _ => None,
        };
        if let Some(t) = tier {
            return Some(items::tool_item(t, k));
        }
    }
    let armor = match kind {
        "helmet" => Some(0u8),
        "chestplate" => Some(1),
        "leggings" => Some(2),
        "boots" => Some(3),
        _ => None,
    };
    if let Some(k) = armor {
        let tier = match mat {
            "leather" => Some(0),
            "iron" => Some(1),
            "golden" | "gold" => Some(1),
            "diamond" => Some(2),
            "steel" => Some(3),
            _ => None,
        };
        if let Some(t) = tier {
            return Some(items::armor_item(t, k));
        }
    }
    None
}

fn resolve_ref(st: &ModState, own_mod: &str, r: &str) -> Option<u16> {
    if let Some((mid, key)) = r.split_once(':') {
        let full = format!("{}:{}", norm(mid), norm(key));
        return st.items.iter().position(|i| i.full_id == full).map(|p| MOD_ITEM_BASE + p as u16);
    }
    if let Some(p) = st.items.iter().position(|i| i.mod_id == own_mod && (i.key == norm(r) || i.full_id == format!("{}:{}", own_mod, norm(r)))) {
        return Some(MOD_ITEM_BASE + p as u16);
    }
    let own_b = format!("{}:{}", own_mod, norm(r));
    if let Some(p) = st.blocks.iter().position(|b| b.mod_id == own_mod && (b.key == norm(r) || b.full_id == own_b)) {
        return Some(block::MOD_BLOCK_BASE as u16 + p as u16);
    }
    if let Some((mid, key)) = r.split_once(':') {
        let full = format!("{}:{}", norm(mid), norm(key));
        if let Some(p) = st.blocks.iter().position(|b| b.full_id == full) {
            return Some(block::MOD_BLOCK_BASE as u16 + p as u16);
        }
    }
    vanilla_item(r)
}

fn read_state(dir: &str) -> (HashMap<String, bool>, Vec<String>) {
    let mut enabled = HashMap::new();
    let mut order = Vec::new();
    if let Ok(text) = fs::read_to_string(format!("{dir}/{STATE_FILE}")) {
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('=') {
                if k == "order" {
                    order = v.split(',').filter(|s| !s.is_empty()).map(|s| s.to_string()).collect();
                } else if let Some(id) = k.strip_prefix("enabled:") {
                    enabled.insert(id.to_string(), v.trim() != "0");
                }
            }
        }
    }
    (enabled, order)
}

fn write_state(st: &ModState) {
    if st.dir.is_empty() {
        return;
    }
    let _ = fs::create_dir_all(&st.dir);
    let mut text = String::new();
    for e in &st.entries {
        if e.error.is_none() {
            text.push_str(&format!("enabled:{}={}\n", e.id, if e.enabled { 1 } else { 0 }));
        }
    }
    let order: Vec<&str> = st.entries.iter().filter(|e| e.error.is_none()).map(|e| e.id.as_str()).collect();
    text.push_str(&format!("order={}\n", order.join(",")));
    let _ = fs::write(format!("{}/{STATE_FILE}", st.dir), text);
}

fn looks_like_mc_pack(p: &std::path::Path) -> bool {
    p.join("pack.mcmeta").exists()
        || p.join("data").is_dir()
        || p.join("assets").is_dir()
        || p.join("fabric.mod.json").exists()
        || p.join("META-INF").is_dir()
}

fn derive_pack_meta(path: &str, files: &[(String, Vec<u8>)]) -> (String, Option<String>, Option<String>, Option<String>) {
    let stem = std::path::Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "mc_pack".to_string());
    let mut id = norm(&stem);
    let mut name = None;
    let mut version = None;
    let mut desc = None;
    if let Some((_, b)) = files.iter().find(|(n, _)| n == "fabric.mod.json") {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(b) {
            if let Some(x) = v.get("id").and_then(|x| x.as_str()) {
                id = norm(x);
            }
            if let Some(x) = v.get("name").and_then(|x| x.as_str()) {
                name = Some(x.to_string());
            }
            if let Some(x) = v.get("version").and_then(|x| x.as_str()) {
                version = Some(x.to_string());
            }
            if let Some(x) = v.get("description").and_then(|x| x.as_str()) {
                desc = Some(x.to_string());
            }
        }
    } else if let Some((_, b)) = files.iter().find(|(n, _)| n == "pack.mcmeta") {
        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(b) {
            if let Some(pack) = v.get("pack") {
                if let Some(s) = pack.get("description") {
                    if let Some(x) = s.as_str() {
                        desc = Some(x.to_string());
                    } else if let Some(x) = s.get("text").and_then(|x| x.as_str()) {
                        desc = Some(x.to_string());
                    }
                }
                if let Some(x) = pack.get("pack_format").and_then(|x| x.as_u64()) {
                    version = Some(format!("format {}", x));
                }
            }
        }
    }
    if !sanitize_id(&id) {
        let clean: String = stem.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        id = format!("mc_pack_{}", if clean.is_empty() { "unknown".to_string() } else { clean });
    }
    (id, name, version, desc)
}

fn mc_recipe_id(st: &ModState, name: &str) -> Option<u16> {
    let n = norm(name);
    if let Some(rest) = n.strip_prefix("minecraft:") {
        return vanilla_item(rest);
    }
    if let Some((ns, key)) = n.split_once(':') {
        let full = format!("{}:{}", norm(ns), norm(key));
        if let Some(p) = st.items.iter().position(|i| i.full_id == full) {
            return Some(MOD_ITEM_BASE + p as u16);
        }
        if let Some(p) = st.blocks.iter().position(|b| b.full_id == full) {
            return Some(block::MOD_BLOCK_BASE as u16 + p as u16);
        }
        return vanilla_item(key);
    }
    vanilla_item(name)
}

fn ing_eq(a: Ingredient, b: Ingredient) -> bool {
    match (a, b) {
        (Ingredient::Item(x), Ingredient::Item(y)) => x == y,
        (Ingredient::AnyLog, Ingredient::AnyLog) => true,
        _ => false,
    }
}

fn resolve_mc_ingredient(st: &ModState, val: &serde_json::Value) -> Option<Ingredient> {
    match val {
        serde_json::Value::String(s) => {
            if let Some(tag) = s.strip_prefix('#') {
                let t = norm(tag.strip_prefix("minecraft:").unwrap_or(tag));
                match t.as_str() {
                    "planks" => Some(Ingredient::Item(block::OAK_PLANKS as u16)),
                    "logs" | "logs_that_burn" | "oak_logs" => Some(Ingredient::AnyLog),
                    "stone_tool_materials" | "stone_crafting_materials" => Some(Ingredient::Item(block::COBBLE as u16)),
                    "coals" => Some(Ingredient::Item(items::ITEM_COAL)),
                    _ => None,
                }
            } else {
                mc_recipe_id(st, s).map(Ingredient::Item)
            }
        }
        serde_json::Value::Object(o) => {
            if let Some(it) = o.get("item").and_then(|x| x.as_str()) {
                mc_recipe_id(st, it).map(Ingredient::Item)
            } else if let Some(tag) = o.get("tag").and_then(|x| x.as_str()) {
                resolve_mc_ingredient(st, &serde_json::Value::String(format!("#{tag}")))
            } else {
                None
            }
        }
        _ => None,
    }
}

fn import_mc_recipe(st: &ModState, data: &[u8]) -> Option<ModRecipeDef> {
    let v: serde_json::Value = serde_json::from_slice(data).ok()?;
    let typ = v.get("type").and_then(|x| x.as_str()).unwrap_or("minecraft:crafting_shaped");
    let typ_short = typ.rsplit(':').next().unwrap_or(typ);
    let result_val = v.get("result")?;
    let (result_name, count) = match result_val {
        serde_json::Value::String(s) => (s.clone(), v.get("count").and_then(|c| c.as_u64()).unwrap_or(1)),
        serde_json::Value::Object(o) => {
            let id = o.get("id").or_else(|| o.get("item"))?.as_str()?.to_string();
            let c = o.get("count").and_then(|c| c.as_u64()).unwrap_or(1);
            (id, c)
        }
        _ => return None,
    };
    let result_id = mc_recipe_id(st, &result_name)?;
    let (pattern_strings, key_map): (Vec<String>, Vec<(char, Ingredient)>) = match typ_short {
        "crafting_shapeless" => {
            let arr = v.get("ingredients")?.as_array()?;
            if arr.is_empty() || arr.len() > 4 {
                return None;
            }
            let mut ings: Vec<Ingredient> = Vec::new();
            for a in arr {
                ings.push(resolve_mc_ingredient(st, a)?);
            }
            let chars = ['A', 'B', 'C', 'D'];
            let mut key_v: Vec<(char, Ingredient)> = Vec::new();
            for (i, ing) in ings.iter().enumerate() {
                if !key_v.iter().any(|(_, e)| ing_eq(*e, *ing)) {
                    key_v.push((chars[i], *ing));
                }
            }
            let ch_for = |ing: Ingredient| -> char {
                key_v.iter().find(|(_, e)| ing_eq(*e, ing)).map(|(c, _)| *c).unwrap_or('A')
            };
            let pattern = match ings.len() {
                1 => vec![format!("{}", ch_for(ings[0]))],
                2 => vec![format!("{}{}", ch_for(ings[0]), ch_for(ings[1]))],
                3 => vec![format!("{}{}{}", ch_for(ings[0]), ch_for(ings[1]), ch_for(ings[2]))],
                _ => vec![
                    format!("{}{}", ch_for(ings[0]), ch_for(ings[1])),
                    format!("{}{}", ch_for(ings[2]), ch_for(ings[3])),
                ],
            };
            (pattern, key_v)
        }
        _ => {
            let pattern_val = v.get("pattern")?.as_array()?;
            let mut pats: Vec<String> = Vec::new();
            for row in pattern_val {
                let s = row.as_str()?;
                if s.chars().count() > 3 || pats.len() >= 3 {
                    return None;
                }
                pats.push(s.to_string());
            }
            if pats.is_empty() {
                return None;
            }
            let key_obj = v.get("key")?.as_object()?;
            let mut key_v: Vec<(char, Ingredient)> = Vec::new();
            for (k, val) in key_obj {
                let ch = k.chars().next()?;
                if k.chars().count() != 1 {
                    return None;
                }
                let ing = resolve_mc_ingredient(st, val)?;
                key_v.push((ch, ing));
            }
            for row in &pats {
                for c in row.chars() {
                    if c != ' ' && !key_v.iter().any(|(k, _)| *k == c) {
                        return None;
                    }
                }
            }
            (pats, key_v)
        }
    };
    let pat_leak: Vec<&'static str> = pattern_strings
        .iter()
        .map(|s| &*Box::leak(s.clone().into_boxed_str()) as &'static str)
        .collect();
    let pattern: &'static [&'static str] = Box::leak(pat_leak.into_boxed_slice());
    let key: &'static [(char, Ingredient)] = Box::leak(key_map.into_boxed_slice());
    Some(ModRecipeDef {
        result: ItemStack::new(result_id, count.clamp(1, 64) as u8),
        pattern,
        key,
    })
}

fn loot_target_from_path(path: &str) -> String {
    let lower = path.to_ascii_lowercase();
    if let Some(idx) = lower.find("/entities/") {
        let rest = &path[idx + "/entities/".len()..];
        let name = rest.split('/').next().unwrap_or("");
        let name = name.strip_suffix(".json").unwrap_or(name);
        return norm(name);
    }
    "chest".to_string()
}

fn import_mc_loot(st: &ModState, data: &[u8], target_hint: &str) -> Vec<ModLootDef> {
    let mut out = Vec::new();
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(data) else { return out };
    let Some(pools) = v.get("pools").and_then(|x| x.as_array()) else { return out };
    let target = norm(target_hint);
    for pool in pools {
        let Some(entries) = pool.get("entries").and_then(|x| x.as_array()) else { continue };
        for e in entries {
            if let Some(name) = e.get("name").and_then(|x| x.as_str()) {
                if let Some(id) = mc_recipe_id(st, name) {
                    out.push(ModLootDef { target: target.clone(), item: id, min: 1, max: 2, chance: 0.75 });
                }
            }
        }
    }
    out
}

fn import_mc_textures(st: &mut ModState, files: &[(String, Vec<u8>)]) -> usize {
    let mut count = 0;
    for (path, bytes) in files {
        let p = path.replace('\\', "/");
        let Some(rest) = p.strip_prefix("assets/") else { continue };
        let Some(tex_idx) = rest.find("/textures/") else { continue };
        let ns = norm(&rest[..tex_idx]);
        let after = &rest[tex_idx + "/textures/".len()..];
        let (kind, name) = if let Some(n) = after.strip_prefix("block/") {
            ("block", n)
        } else if let Some(n) = after.strip_prefix("blocks/") {
            ("block", n)
        } else if let Some(n) = after.strip_prefix("item/") {
            ("item", n)
        } else if let Some(n) = after.strip_prefix("items/") {
            ("item", n)
        } else {
            continue;
        };
        let Some(tex_name) = name.strip_suffix(".png") else { continue };
        let Some(px) = crate::packfs::decode_png_16(bytes) else { continue };
        let tex_name_n = norm(tex_name);
        let mut tiles: Vec<u8> = Vec::new();
        if kind == "block" {
            if ns == "minecraft" {
                if let Some(id) = vanilla_item(&tex_name_n) {
                    if id > 0 && (id as usize) < block::BLOCK_COUNT {
                        let d = block::def(id as u8);
                        for t in [d.top, d.bottom, d.side] {
                            if !tiles.contains(&t) {
                                tiles.push(t);
                            }
                        }
                    }
                }
            }
            if tiles.is_empty() {
                let full = format!("{}:{}", ns, tex_name_n);
                if let Some(b) = st.blocks.iter().find(|b| b.full_id == full) {
                    tiles.push(b.def.top);
                }
            }
        } else {
            let full = format!("{}:{}", ns, tex_name_n);
            if let Some(it) = st.items.iter().find(|i| i.full_id == full) {
                tiles.push(it.tile);
            } else if ns == "minecraft" {
                if let Some(id) = vanilla_item(&tex_name_n) {
                    let tile = items::item_props(id).tile;
                    tiles.push(tile);
                }
            }
        }
        for tile in tiles {
            st.textures.retain(|(t, _)| *t != tile);
            st.textures.push((tile, px));
            count += 1;
        }
    }
    count
}

pub fn load_from_dir(dir: &str) {
    let (enabled_map, order) = read_state(dir);
    enum SourceKind {
        Manifest(String),
        McPack(String),
    }
    let mut sources: Vec<(String, SourceKind)> = Vec::new();
    if let Ok(rd) = fs::read_dir(dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            let name = ent.file_name().to_string_lossy().to_string();
            if name == STATE_FILE || name.starts_with('.') {
                continue;
            }
            if p.is_dir() {
                let m = p.join("mod.json");
                if m.exists() {
                    let mp = m.to_string_lossy().to_string();
                    sources.push((mp.clone(), SourceKind::Manifest(mp)));
                } else if looks_like_mc_pack(&p) {
                    let pp = p.to_string_lossy().to_string();
                    sources.push((pp.clone(), SourceKind::McPack(pp)));
                }
            } else if name.ends_with(".json") {
                let pp = p.to_string_lossy().to_string();
                sources.push((pp.clone(), SourceKind::Manifest(pp)));
            } else if name.ends_with(".zip") || name.ends_with(".jar") {
                let pp = p.to_string_lossy().to_string();
                sources.push((pp.clone(), SourceKind::McPack(pp)));
            }
        }
    }
    sources.sort_by(|a, b| a.0.cmp(&b.0));

    struct ParsedSource {
        path: String,
        manifest: Option<Manifest>,
        error: Option<String>,
        pack_files: Option<Vec<(String, Vec<u8>)>>,
    }
    let mut parsed: Vec<ParsedSource> = Vec::new();
    for (path, kind) in sources {
        match kind {
            SourceKind::Manifest(f) => {
                let res = fs::read_to_string(&f)
                    .map_err(|e| e.to_string())
                    .and_then(|t| serde_json::from_str::<Manifest>(&t).map_err(|e| e.to_string()));
                match res {
                    Ok(m) => {
                        if !sanitize_id(&m.id) {
                            parsed.push(ParsedSource { path: f, manifest: None, error: Some("invalid or missing mod id".to_string()), pack_files: None });
                        } else {
                            parsed.push(ParsedSource { path: f, manifest: Some(m), error: None, pack_files: None });
                        }
                    }
                    Err(e) => parsed.push(ParsedSource { path: f, manifest: None, error: Some(format!("parse error: {e}")), pack_files: None }),
                }
            }
            SourceKind::McPack(f) => match crate::packfs::read_source(std::path::Path::new(&f)) {
                Ok(files) => {
                    // a pack archive/folder may carry our own mod.json next to Minecraft data/assets
                    let embedded = files
                        .iter()
                        .find(|(n, _)| n == "mod.json")
                        .and_then(|(_, b)| serde_json::from_slice::<Manifest>(b).ok());
                    let manifest = match embedded {
                        Some(m) if sanitize_id(&m.id) => m,
                        _ => {
                            let (id, name, version, desc) = derive_pack_meta(&f, &files);
                            Manifest {
                                id: id.clone(),
                                name: Some(name.unwrap_or_else(|| id.clone())),
                                version,
                                description: Some(desc.unwrap_or_else(|| "Minecraft data/resource pack".to_string())),
                                items: Vec::new(),
                                blocks: Vec::new(),
                                recipes: Vec::new(),
                                loot: Vec::new(),
                            }
                        }
                    };
                    parsed.push(ParsedSource { path: f, manifest: Some(manifest), error: None, pack_files: Some(files) });
                }
                Err(e) => parsed.push(ParsedSource { path: f, manifest: None, error: Some(format!("pack read error: {e}")), pack_files: None }),
            },
        }
    }
    parsed.sort_by_key(|p| {
        let id = p.manifest.as_ref().map(|m| m.id.clone()).unwrap_or_default();
        let pos = order.iter().position(|o| *o == id).unwrap_or(usize::MAX);
        (pos, p.path.clone())
    });

    let mut st = ModState::empty();
    st.dir = dir.to_string();
    let mut enabled_manifests: Vec<(usize, Manifest, Option<Vec<(String, Vec<u8>)>>)> = Vec::new();
    for ps in parsed {
        let stem = std::path::Path::new(&ps.path)
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| ps.path.clone());
        if let Some(m) = ps.manifest {
            let id = m.id.clone();
            if st.entries.iter().any(|e| e.id == id) {
                st.entries.push(ModEntry {
                    id: format!("{}#{}", id, stem),
                    name: id,
                    version: String::new(),
                    description: String::new(),
                    enabled: false,
                    path: ps.path,
                    item_count: 0,
                    block_count: 0,
                    recipe_count: 0,
                    loot_count: 0,
                    error: Some("duplicate mod id".to_string()),
                });
                continue;
            }
            let enabled = enabled_map.get(&id).copied().unwrap_or(true);
            let idx = st.entries.len();
            st.entries.push(ModEntry {
                id,
                name: m.name.clone().unwrap_or_else(|| m.id.clone()),
                version: m.version.clone().unwrap_or_else(|| "1.0".to_string()),
                description: m.description.clone().unwrap_or_default(),
                enabled,
                path: ps.path,
                item_count: m.items.len(),
                block_count: m.blocks.len(),
                recipe_count: m.recipes.len(),
                loot_count: m.loot.len(),
                error: None,
            });
            if enabled {
                enabled_manifests.push((idx, m, ps.pack_files));
            }
        } else {
            st.entries.push(ModEntry {
                id: stem.clone(),
                name: stem,
                version: String::new(),
                description: String::new(),
                enabled: false,
                path: ps.path,
                item_count: 0,
                block_count: 0,
                recipe_count: 0,
                loot_count: 0,
                error: ps.error,
            });
        }
    }

    const BLOCK_TILES: [u8; 10] = [58, 59, 60, 61, 62, 63, 91, 92, 93, 94];
    // phase 1: register blocks and items for enabled mods
    for (idx, m, _) in &enabled_manifests {
        let mod_id = m.id.clone();
        let mut errors: Vec<String> = Vec::new();
        for spec in &m.blocks {
            let key = norm(&spec.id);
            if !sanitize_id(&key) {
                errors.push(format!("bad block id '{}'", spec.id));
                continue;
            }
            let full_id = format!("{}:{}", mod_id, key);
            if st.blocks.len() >= block::MOD_BLOCK_COUNT as usize {
                errors.push("too many mod blocks (max 10)".to_string());
                break;
            }
            let bid = block::MOD_BLOCK_BASE + st.blocks.len() as u8;
            let tile = BLOCK_TILES[st.blocks.len()];
            let name: &'static str = Box::leak(spec.name.clone().into_boxed_str());
            let def: &'static BlockDef = Box::leak(Box::new(BlockDef {
                name,
                kind: BlockKind::Cube,
                top: tile,
                bottom: tile,
                side: tile,
                solid: spec.solid,
                opaque: spec.opaque && spec.solid,
                hardness: spec.hardness.max(0.05),
                drop: bid,
                replaceable: false,
            }));
            st.blocks.push(ModBlockDef { mod_id: mod_id.clone(), key: key.clone(), full_id, def, color: spec.color });
        }
        for spec in &m.items {
            let key = norm(&spec.id);
            if !sanitize_id(&key) {
                errors.push(format!("bad item id '{}'", spec.id));
                continue;
            }
            let full_id = format!("{}:{}", mod_id, key);
            if st.items.iter().any(|i| i.full_id == full_id) {
                errors.push(format!("duplicate item '{}'", spec.id));
                continue;
            }
            if st.items.len() >= MAX_MOD_ITEMS {
                errors.push("too many mod items (max 3)".to_string());
                break;
            }
            let tile = MOD_TILE_BASE + st.items.len() as u8;
            let name: &'static str = Box::leak(spec.name.clone().into_boxed_str());
            st.items.push(ModItemDef {
                mod_id: mod_id.clone(),
                key: key.clone(),
                full_id,
                name,
                tile,
                color: spec.color,
                max_stack: spec.max_stack.clamp(1, 64),
                food: spec.food,
                damage: spec.damage.max(0.0),
                cooldown: spec.cooldown.max(0.0),
                reach: spec.reach.max(0.0),
                durability: spec.durability,
            });
        }
        if !errors.is_empty() {
            st.entries[*idx].error = Some(errors.join("; "));
        }
    }
    // phase 2: recipes and loot declared in mod.json manifests
    for (idx, m, _) in &enabled_manifests {
        let mod_id = m.id.clone();
        let mut errors: Vec<String> = Vec::new();
        for r in &m.recipes {
            let Some(result_id) = resolve_ref(&st, &mod_id, &r.result) else {
                errors.push(format!("unknown recipe result '{}'", r.result));
                continue;
            };
            if r.pattern.is_empty() || r.pattern.len() > 3 {
                errors.push("recipe pattern must have 1..3 rows".to_string());
                continue;
            }
            let w = r.pattern.iter().map(|row| row.chars().count()).max().unwrap_or(0);
            if w == 0 || w > 3 {
                errors.push("recipe pattern must be 1..3 columns wide".to_string());
                continue;
            }
            let mut kd: Vec<(char, Ingredient)> = Vec::new();
            let mut bad = false;
            for (ch_s, item_ref) in &r.key {
                let Some(ch) = ch_s.chars().next() else { continue };
                if ch == ' ' || ch_s.chars().count() != 1 {
                    errors.push(format!("bad recipe key '{}'", ch_s));
                    bad = true;
                    break;
                }
                let Some(id) = resolve_ref(&st, &mod_id, item_ref) else {
                    errors.push(format!("unknown recipe ingredient '{}'", item_ref));
                    bad = true;
                    break;
                };
                kd.push((ch, Ingredient::Item(id)));
            }
            if bad {
                continue;
            }
            for row in &r.pattern {
                if row.chars().any(|c| c != ' ' && !kd.iter().any(|(k, _)| *k == c)) {
                    errors.push("recipe pattern uses an unmapped key".to_string());
                    bad = true;
                    break;
                }
            }
            if bad {
                continue;
            }
            let pat: Vec<&'static str> = r.pattern.iter().map(|s| &*Box::leak(s.clone().into_boxed_str()) as &'static str).collect();
            let pattern: &'static [&'static str] = Box::leak(pat.into_boxed_slice());
            let key: &'static [(char, Ingredient)] = Box::leak(kd.into_boxed_slice());
            st.recipes.push(ModRecipeDef {
                result: ItemStack::new(result_id, r.count.clamp(1, 64)),
                pattern,
                key,
            });
        }
        for l in &m.loot {
            let Some(id) = resolve_ref(&st, &mod_id, &l.item) else {
                errors.push(format!("unknown loot item '{}'", l.item));
                continue;
            };
            st.loot.push(ModLootDef {
                target: norm(&l.target),
                item: id,
                min: l.min.clamp(1, 64),
                max: l.max.clamp(l.min.max(1), 64),
                chance: l.chance.clamp(0.0, 1.0),
            });
        }
        if !errors.is_empty() {
            let msg = errors.join("; ");
            match st.entries[*idx].error.as_mut() {
                Some(e) => { e.push_str("; "); e.push_str(&msg); }
                None => st.entries[*idx].error = Some(msg),
            }
        }
    }
    // phase 2b: Minecraft data/resource packs (recipes, loot tables, PNG textures)
    for (idx, _m, files) in &enabled_manifests {
        let Some(files) = files else { continue };
        let mut mc_recipes = 0usize;
        let mut mc_loot = 0usize;
        for (path, bytes) in files {
            let pl = path.to_ascii_lowercase();
            if !pl.ends_with(".json") {
                continue;
            }
            if pl.starts_with("data/") && (pl.contains("/recipe/") || pl.contains("/recipes/")) {
                let res = import_mc_recipe(&st, bytes);
                if let Some(r) = res {
                    st.recipes.push(r);
                    mc_recipes += 1;
                }
            } else if pl.starts_with("data/") && (pl.contains("/loot_table/") || pl.contains("/loot_tables/")) {
                let target = loot_target_from_path(path);
                let mut defs = import_mc_loot(&st, bytes, &target);
                if !defs.is_empty() {
                    mc_loot += defs.len();
                    st.loot.append(&mut defs);
                }
            }
        }
        let mc_tex = import_mc_textures(&mut st, files);
        if mc_recipes > 0 || mc_loot > 0 || mc_tex > 0 {
            st.entries[*idx].recipe_count += mc_recipes;
            st.entries[*idx].loot_count += mc_loot;
            let note = format!(
                " [MC data/assets: {} recipes, {} loot, {} textures; Java code skipped]",
                mc_recipes, mc_loot, mc_tex
            );
            st.entries[*idx].description.push_str(&note);
        } else if _m.items.is_empty() && _m.blocks.is_empty() {
            st.entries[*idx]
                .description
                .push_str(" [Minecraft Java mod: code cannot run here; no data/assets found]");
        }
    }
    if let Ok(mut guard) = state().lock() {
        *guard = st;
    }
}

pub fn entries() -> Vec<ModEntry> {
    state().lock().map(|s| s.entries.clone()).unwrap_or_default()
}

pub fn mods_directory() -> String {
    state().lock().map(|s| s.dir.clone()).unwrap_or_default()
}

pub fn toggle(index: usize) {
    if let Ok(mut st) = state().lock() {
        if let Some(e) = st.entries.get_mut(index) {
            if e.error.is_none() {
                e.enabled = !e.enabled;
                write_state(&st);
            }
        }
    }
}

/// Move a mod up (-1) or down (+1) in the load order.
pub fn move_entry(index: usize, delta: i32) {
    if let Ok(mut st) = state().lock() {
        let n = st.entries.len() as i32;
        let target = index as i32 + delta;
        if index >= n as usize || target < 0 || target >= n {
            return;
        }
        st.entries.swap(index, target as usize);
        write_state(&st);
    }
}

pub fn mod_item_props(id: u16) -> Option<ItemProps> {
    let idx = id.checked_sub(MOD_ITEM_BASE)? as usize;
    let st = state().lock().ok()?;
    let it = st.items.get(idx)?;
    Some(ItemProps {
        name: it.name,
        tile: it.tile,
        max_stack: it.max_stack,
        tool: None,
        food: it.food.map(|h| (h, false)),
    })
}

fn mod_item_field<T>(id: u16, f: impl FnOnce(&ModItemDef) -> T) -> Option<T> {
    let idx = id.checked_sub(MOD_ITEM_BASE)? as usize;
    let st = state().lock().ok()?;
    let it = st.items.get(idx)?;
    Some(f(it))
}

pub fn mod_item_damage(id: u16) -> Option<f32> { mod_item_field(id, |i| i.damage) }
pub fn mod_item_cooldown(id: u16) -> Option<f32> { mod_item_field(id, |i| i.cooldown) }
pub fn mod_item_reach(id: u16) -> Option<f32> { mod_item_field(id, |i| i.reach) }
pub fn mod_item_durability(id: u16) -> Option<u16> {
    let d = mod_item_field(id, |i| i.durability)?;
    if d > 0 { Some(d) } else { None }
}

pub fn mod_block_def(id: u8) -> Option<&'static BlockDef> {
    let idx = id.checked_sub(block::MOD_BLOCK_BASE)? as usize;
    let st = state().lock().ok()?;
    st.blocks.get(idx).map(|b| b.def)
}

pub fn mod_block_def_by_item(id: u16) -> Option<&'static BlockDef> {
    if !is_mod_block_id(id) { return None; }
    mod_block_def(id as u8)
}

pub fn is_mod_block_id(id: u16) -> bool {
    let Some(idx) = id.checked_sub(block::MOD_BLOCK_BASE as u16) else { return false };
    if idx >= block::MOD_BLOCK_COUNT as u16 { return false; }
    state().lock().map(|st| (idx as usize) < st.blocks.len()).unwrap_or(false)
}

pub fn mod_block_light(id: u8) -> u8 {
    // light value isn't stored in BlockDef; derive a stable glow for mod blocks named *glow* is not possible,
    // so mod blocks stay unlit unless extended later.
    let _ = id;
    0
}

/// (tile id, rgb colour) for every registered mod item.
pub fn painted_item_tiles() -> Vec<(u8, [u8; 3])> {
    let st = match state().lock() {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    st.items.iter().map(|i| (i.tile, i.color)).collect()
}

/// All painted mod tiles: item icons plus mod block faces.
/// 16x16 RGBA texture overrides imported from Minecraft resource packs.
pub fn texture_patches() -> Vec<(u8, [u8; 1024])> {
    state().lock().map(|s| s.textures.clone()).unwrap_or_default()
}

pub fn painted_tiles() -> Vec<(u8, [u8; 3])> {
    let st = match state().lock() {
        Ok(s) => s,
        Err(_) => return Vec::new(),
    };
    let mut out: Vec<(u8, [u8; 3])> = st.items.iter().map(|i| (i.tile, i.color)).collect();
    for b in &st.blocks {
        out.push((b.def.top, b.color));
    }
    out
}

pub fn append_recipes(v: &mut Vec<Recipe>) {
    let st = match state().lock() {
        Ok(s) => s,
        Err(_) => return,
    };
    for r in &st.recipes {
        v.push(Recipe { result: r.result, pattern: r.pattern, key: r.key });
    }
}

pub fn roll_loot(target: &str, rng: &mut Rng) -> Vec<ItemStack> {
    let mut out = Vec::new();
    let t = norm(target);
    // copy the matching loot rows and release the state lock BEFORE building ItemStack values
    // (ItemStack::new checks mod item durability, which locks the same mutex again)
    let rows: Vec<(u16, u8, u8, f32)> = match state().lock() {
        Ok(st) => st
            .loot
            .iter()
            .filter(|l| {
                l.target == "all"
                    || l.target == t
                    || (l.target == "all_mobs" && t != "chest")
                    || (l.target == "all_chests" && t == "chest")
            })
            .map(|l| (l.item, l.min, l.max, l.chance))
            .collect(),
        Err(_) => return out,
    };
    for (item, min, max, chance) in rows {
        if rng.f32() >= chance {
            continue;
        }
        let count = if max <= min { min } else { min + rng.int((max - min) as i32 + 1) as u8 };
        out.push(ItemStack::new(item, count.max(1)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_driven_mods_load_items_recipes_loot_and_errors() {
        let dir = std::env::temp_dir().join(format!("mcr_mods_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("ruby_mod")).unwrap();
        fs::write(
            dir.join("ruby_mod/mod.json"),
            r#"{
                "id": "ruby_mod",
                "name": "Ruby Mod",
                "version": "1.2",
                "description": "test mod",
                "items": [
                    {"id": "ruby", "name": "Ruby", "color": [220, 40, 70], "max_stack": 16},
                    {"id": "ruby_bread", "name": "Ruby Bread", "color": [230, 170, 80], "food": 5.0}
                ],
                "recipes": [
                    {"result": "ruby", "count": 2, "pattern": ["RR", "RR"], "key": {"R": "diamond"}},
                    {"result": "ruby_bread", "count": 1, "pattern": ["RR"], "key": {"R": "ruby_mod:ruby"}}
                ],
                "loot": [
                    {"item": "ruby", "min": 1, "max": 2, "chance": 1.0, "target": "zombie"}
                ]
            }"#,
        )
        .unwrap();
        fs::write(dir.join("broken.json"), "{ not valid json").unwrap();
        load_from_dir(dir.to_str().unwrap());
        let es = entries();
        assert_eq!(es.len(), 2, "two files discovered");
        let ruby = es.iter().find(|e| e.id == "ruby_mod").expect("ruby mod");
        assert_eq!(ruby.name, "Ruby Mod");
        assert_eq!((ruby.item_count, ruby.recipe_count, ruby.loot_count), (2, 2, 1));
        assert!(ruby.error.is_none());
        let broken = es.iter().find(|e| e.error.is_some()).expect("broken mod error entry");
        assert!(broken.error.as_ref().unwrap().contains("parse error"));
        // items registered at 400+ with props
        let p = items::item_props(MOD_ITEM_BASE);
        assert_eq!(p.name, "Ruby");
        assert_eq!(p.max_stack, 16);
        assert_eq!(p.tile, MOD_TILE_BASE);
        assert_eq!(items::item_props(MOD_ITEM_BASE + 1).food, Some((5.0, false)));
        assert_eq!(
            painted_item_tiles(),
            vec![(MOD_TILE_BASE, [220, 40, 70]), (MOD_TILE_BASE + 1, [230, 170, 80])]
        );
        // recipes appended
        let mut recs = Vec::new();
        append_recipes(&mut recs);
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0].result.id, MOD_ITEM_BASE);
        assert_eq!(recs[0].result.count, 2);
        // loot roll for zombie includes the mod item
        let mut rng = Rng::new(7);
        let loot = roll_loot("zombie", &mut rng);
        assert!(loot.iter().any(|s| s.id == MOD_ITEM_BASE && s.count >= 1 && s.count <= 2));
        assert!(roll_loot("chest", &mut Rng::new(7)).is_empty());
        // disable persists, reload removes items; reorder persists
        let ri = entries().iter().position(|e| e.id == "ruby_mod").unwrap();
        toggle(ri);
        let es = entries();
        assert_eq!(es.len(), 2);
        load_from_dir(dir.to_str().unwrap());
        assert!(entries().iter().any(|e| e.id == "ruby_mod" && !e.enabled));
        assert_eq!(items::item_props(MOD_ITEM_BASE).name, "UNKNOWN", "disabled mod items are not registered after reload");
        let ri = entries().iter().position(|e| e.id == "ruby_mod").unwrap();
        toggle(ri);
        load_from_dir(dir.to_str().unwrap());
        assert_eq!(items::item_props(MOD_ITEM_BASE).name, "Ruby");
        let before: Vec<String> = entries().iter().filter(|e| e.error.is_none()).map(|e| e.id.clone()).collect();
        assert_eq!(before, vec!["ruby_mod".to_string()]);
        // clean up and reset global state
        load_from_dir("/nonexistent_mcr_mods_dir");
        assert!(entries().is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn minecraft_recipe_and_loot_import_helpers_parse_vanilla_names() {
        let st = ModState::empty();
        let shapeless = br#"{"type":"minecraft:crafting_shapeless","ingredients":[{"item":"minecraft:oak_log"}],"result":{"id":"minecraft:oak_planks","count":4}}"#;
        let r = import_mc_recipe(&st, shapeless).expect("shapeless oak planks recipe");
        assert_eq!(r.result.id, block::OAK_PLANKS as u16);
        assert_eq!(r.result.count, 4);
        assert_eq!(r.pattern, &["A"]);
        let shaped = br#"{"type":"minecraft:crafting_shaped","pattern":["CCC"," S "," S "],"key":{"C":{"item":"minecraft:cobblestone"},"S":{"item":"minecraft:stick"}},"result":{"id":"minecraft:stone_pickaxe","count":1}}"#;
        let r = import_mc_recipe(&st, shaped).expect("stone pickaxe recipe");
        assert_eq!(r.result.id, items::tool_item(1, items::ToolKind::Pickaxe));
        assert_eq!(r.pattern.len(), 3);
        let loot = br#"{"pools":[{"rolls":1,"entries":[{"type":"minecraft:item","name":"minecraft:iron_ingot"}]}]}"#;
        let defs = import_mc_loot(&st, loot, "chest");
        assert_eq!(defs.len(), 1);
        assert_eq!(defs[0].item, items::ITEM_IRON_INGOT);
        assert_eq!(defs[0].target, "chest");
    }
}
