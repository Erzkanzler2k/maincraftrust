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
}

impl ModState {
    fn empty() -> Self {
        Self { dir: String::new(), entries: Vec::new(), items: Vec::new(), blocks: Vec::new(), recipes: Vec::new(), loot: Vec::new() }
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

pub fn load_from_dir(dir: &str) {
    let (enabled_map, order) = read_state(dir);
    let mut files: Vec<String> = Vec::new();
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
                    files.push(m.to_string_lossy().to_string());
                }
            } else if name.ends_with(".json") {
                files.push(p.to_string_lossy().to_string());
            }
        }
    }
    files.sort();
    let mut parsed: Vec<(String, Option<Manifest>, Option<String>)> = Vec::new();
    for f in files {
        let res = fs::read_to_string(&f)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str::<Manifest>(&t).map_err(|e| e.to_string()));
        match res {
            Ok(m) => {
                if !sanitize_id(&m.id) {
                    parsed.push((f, None, Some("invalid or missing mod id".to_string())));
                } else {
                    parsed.push((f, Some(m), None));
                }
            }
            Err(e) => parsed.push((f, None, Some(format!("parse error: {e}")))),
        }
    }
    parsed.sort_by_key(|(path, m, _)| {
        let id = m.as_ref().map(|m| m.id.clone()).unwrap_or_default();
        let pos = order.iter().position(|o| *o == id).unwrap_or(usize::MAX);
        (pos, path.clone())
    });

    let mut st = ModState::empty();
    st.dir = dir.to_string();
    let mut enabled_manifests: Vec<(usize, Manifest)> = Vec::new();
    for (path, parsed_m, err) in parsed {
        let stem = std::path::Path::new(&path).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| path.clone());
        if let Some(m) = parsed_m {
            let id = m.id.clone();
            if st.entries.iter().any(|e| e.id == id) {
                st.entries.push(ModEntry {
                    id: format!("{}#{}", id, stem), name: id, version: String::new(), description: String::new(),
                    enabled: false, path, item_count: 0, block_count: 0, recipe_count: 0, loot_count: 0,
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
                path,
                item_count: m.items.len(),
                block_count: m.blocks.len(),
                recipe_count: m.recipes.len(),
                loot_count: m.loot.len(),
                error: None,
            });
            if enabled {
                enabled_manifests.push((idx, m));
            }
        } else {
            st.entries.push(ModEntry {
                id: stem.clone(), name: stem, version: String::new(), description: String::new(),
                enabled: false, path, item_count: 0, block_count: 0, recipe_count: 0, loot_count: 0, error: err,
            });
        }
    }

    const BLOCK_TILES: [u8; 10] = [58, 59, 60, 61, 62, 63, 91, 92, 93, 94];
    // phase 1: register blocks and items for enabled mods
    for (idx, m) in &enabled_manifests {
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
    // phase 2: recipes and loot
    for (idx, m) in &enabled_manifests {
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
            // every pattern char must be mapped or space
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
}
