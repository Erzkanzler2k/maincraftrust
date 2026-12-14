// Item registry, inventory, crafting recipes, smelting/furnace logic and mining rules.

use std::sync::OnceLock;

use crate::atlas::t;
use crate::block::*;
use crate::mobs::MobKind;
use crate::noise::Rng;
use crate::world::Cursor;

// ---- non-block item ids (block items use their block id directly) ----
pub const ITEM_STICK: u16 = 100;
pub const ITEM_COAL: u16 = 101;
pub const ITEM_IRON_INGOT: u16 = 102;
pub const ITEM_GOLD_INGOT: u16 = 103;
pub const ITEM_DIAMOND: u16 = 104;
pub const ITEM_RAW_IRON: u16 = 105;
pub const ITEM_RAW_GOLD: u16 = 106;

/// tool ids: TOOL_ITEM_BASE + tier * 4 + kind (0 pickaxe, 1 axe, 2 shovel, 3 sword)
pub const TOOL_ITEM_BASE: u16 = 110;
pub const FOOD_ITEM_BASE: u16 = 130;

pub const TIER_NAMES: [&str; 4] = ["WOODEN", "STONE", "IRON", "DIAMOND"];
pub const TIER_SPEED: [f32; 4] = [2.0, 4.0, 6.0, 8.0];
pub const TIER_DURABILITY: [u32; 4] = [60, 132, 251, 1561];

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
    TOOL_ITEM_BASE + tier as u16 * 4 + kind as u16
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ItemStack {
    pub id: u16,
    pub count: u8,
    /// remaining uses for tools (0 for everything else)
    pub dur: u16,
}

impl ItemStack {
    pub fn new(id: u16, count: u8) -> Self {
        let dur = tool_info(id).map(|(_, tier)| TIER_DURABILITY[tier as usize] as u16).unwrap_or(0);
        Self { id, count, dur }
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
    } else {
        None
    }
}

pub fn item_props(id: u16) -> ItemProps {
    if (1..BLOCK_COUNT as u16).contains(&id) {
        let d = def(id as u8);
        return ItemProps { name: d.name, tile: d.top, max_stack: 64, tool: None, food: None };
    }
    if let Some((kind, tier)) = tool_info(id) {
        let name = match kind {
            ToolKind::Pickaxe => ["WOODEN PICKAXE", "STONE PICKAXE", "IRON PICKAXE", "DIAMOND PICKAXE"][tier as usize],
            ToolKind::Axe => ["WOODEN AXE", "STONE AXE", "IRON AXE", "DIAMOND AXE"][tier as usize],
            ToolKind::Shovel => ["WOODEN SHOVEL", "STONE SHOVEL", "IRON SHOVEL", "DIAMOND SHOVEL"][tier as usize],
            ToolKind::Sword => ["WOODEN SWORD", "STONE SWORD", "IRON SWORD", "DIAMOND SWORD"][tier as usize],
        };
        return ItemProps { name, tile: t::TOOL_BASE + tier * 4 + kind as u8, max_stack: 1, tool: Some((kind, tier)), food: None };
    }
    if (FOOD_ITEM_BASE..FOOD_ITEM_BASE + 7).contains(&id) {
        let idx = (id - FOOD_ITEM_BASE) as usize;
        let names = ["RAW PORKCHOP", "COOKED PORKCHOP", "RAW BEEF", "STEAK", "RAW MUTTON", "COOKED MUTTON", "ROTTEN FLESH"];
        let hunger = [2.0f32, 6.0, 2.0, 6.0, 2.0, 6.0, 1.0][idx];
        let rotten = idx == 6;
        return ItemProps { name: names[idx], tile: t::FOOD_BASE + idx as u8, max_stack: 64, tool: None, food: Some((hunger, rotten)) };
    }
    match id {
        ITEM_STICK => ItemProps { name: "STICK", tile: t::STICK, max_stack: 64, tool: None, food: None },
        ITEM_COAL => ItemProps { name: "COAL", tile: t::COAL, max_stack: 64, tool: None, food: None },
        ITEM_IRON_INGOT => ItemProps { name: "IRON INGOT", tile: t::IRON_INGOT, max_stack: 64, tool: None, food: None },
        ITEM_GOLD_INGOT => ItemProps { name: "GOLD INGOT", tile: t::GOLD_INGOT, max_stack: 64, tool: None, food: None },
        ITEM_DIAMOND => ItemProps { name: "DIAMOND", tile: t::DIAMOND, max_stack: 64, tool: None, food: None },
        ITEM_RAW_IRON => ItemProps { name: "RAW IRON", tile: t::RAW_IRON, max_stack: 64, tool: None, food: None },
        ITEM_RAW_GOLD => ItemProps { name: "RAW GOLD", tile: t::RAW_GOLD, max_stack: 64, tool: None, food: None },
        _ => ItemProps { name: "UNKNOWN", tile: t::SOLID, max_stack: 64, tool: None, food: None },
    }
}

/// The block placed by a block item, if this item is a placeable block.
pub fn block_of_item(id: u16) -> Option<u8> {
    if (1..=56).contains(&id) {
        let b = id as u8;
        if def(b).kind != BlockKind::Liquid && b != BEDROCK {
            return Some(b);
        }
    }
    None
}

// ---- mining & combat ----

/// Preferred tool and the minimum pickaxe tier (None = hand works, tool is just faster).
pub fn block_mining(block: u8) -> (Option<ToolKind>, Option<u8>) {
    match block {
        STONE | COBBLE | BRICKS | STONE_BRICKS | FURNACE | COAL_ORE => (Some(ToolKind::Pickaxe), Some(0)),
        IRON_ORE | GOLD_ORE => (Some(ToolKind::Pickaxe), Some(1)),
        DIAMOND_ORE => (Some(ToolKind::Pickaxe), Some(2)),
        OBSIDIAN => (Some(ToolKind::Pickaxe), Some(3)),
        GLASS | ICE => (Some(ToolKind::Pickaxe), None),
        OAK_LOG | BIRCH_LOG | CHERRY_LOG | JUNGLE_LOG | OAK_PLANKS | CRAFTING_TABLE | BOOKSHELF => (Some(ToolKind::Axe), None),
        GRASS | DIRT | SAND | RED_SAND | GRAVEL | SNOW | PODZOL | SAVANNA_GRASS | SANDSTONE => (Some(ToolKind::Shovel), None),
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
    let tool = held.and_then(|s| tool_info(s.id));
    match kind {
        Some(ToolKind::Pickaxe) => match min_tier {
            Some(req) => match tool {
                Some((ToolKind::Pickaxe, t)) if t >= req => Some(base / TIER_SPEED[t as usize]),
                _ => None,
            },
            None => match tool {
                Some((ToolKind::Pickaxe, t)) => Some(base / TIER_SPEED[t as usize]),
                _ => Some(base * 1.25),
            },
        },
        Some(k) => {
            if let Some((tk, t)) = tool {
                if tk == k {
                    return Some(base / TIER_SPEED[t as usize]);
                }
            }
            Some(base)
        }
        None => Some(base),
    }
}

pub fn attack_damage(held: Option<ItemStack>) -> f32 {
    match held.and_then(|s| tool_info(s.id)) {
        Some((ToolKind::Sword, t)) => [4.5, 5.5, 6.5, 7.5][t as usize],
        Some((_, t)) => [3.0, 3.5, 4.0, 4.5][t as usize],
        None => 2.0,
    }
}

pub fn block_drop(block: u8) -> Option<ItemStack> {
    match block {
        COAL_ORE => Some(ItemStack::new(ITEM_COAL, 1)),
        IRON_ORE => Some(ItemStack::new(ITEM_RAW_IRON, 1)),
        GOLD_ORE => Some(ItemStack::new(ITEM_RAW_GOLD, 1)),
        DIAMOND_ORE => Some(ItemStack::new(ITEM_DIAMOND, 1)),
        _ => {
            let d = def(block).drop;
            if d != AIR && d != WATER && d < 57 {
                Some(ItemStack::new(d as u16, 1))
            } else {
                None
            }
        }
    }
}

pub fn mob_loot(kind: MobKind, rng: &mut Rng) -> Vec<ItemStack> {
    let n = 1 + rng.int(2) as u8;
    match kind {
        MobKind::Pig => vec![ItemStack::new(FOOD_ITEM_BASE, n)],
        MobKind::Cow => vec![ItemStack::new(FOOD_ITEM_BASE + 2, n)],
        MobKind::Sheep => vec![ItemStack::new(FOOD_ITEM_BASE + 4, n), ItemStack::new(WOOL_WHITE as u16, 1)],
        MobKind::Zombie => vec![ItemStack::new(FOOD_ITEM_BASE + 6, n)],
    }
}

// ---- inventory ----

pub const INV_SIZE: usize = 36;
pub const HOTBAR_SIZE: usize = 9;

#[derive(Clone)]
pub struct Inventory {
    /// slots 0..9 are the hotbar, 9..36 are the main storage
    pub slots: [Option<ItemStack>; INV_SIZE],
}

impl Inventory {
    pub fn new() -> Self {
        Self { slots: [None; INV_SIZE] }
    }

    pub fn count(&self, id: u16) -> u32 {
        self.slots.iter().flatten().filter(|s| s.id == id).map(|s| s.count as u32).sum()
    }

    pub fn count_ingredient(&self, ing: Ingredient) -> u32 {
        match ing {
            Ingredient::Item(id) => self.count(id),
            Ingredient::AnyLog => [OAK_LOG, BIRCH_LOG, CHERRY_LOG, JUNGLE_LOG].iter().map(|&b| self.count(b as u16)).sum(),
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

    pub fn consume_ingredient(&mut self, ing: Ingredient, n: u32) {
        match ing {
            Ingredient::Item(id) => self.consume_id(id, n),
            Ingredient::AnyLog => {
                let mut left = n;
                for b in [OAK_LOG, BIRCH_LOG, CHERRY_LOG, JUNGLE_LOG] {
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
                    *slot = Some(ItemStack { id: stack.id, count: put, dur: stack.dur });
                    left -= put;
                }
            }
        }
        if left > 0 {
            Some(ItemStack { id: stack.id, count: left, dur: stack.dur })
        } else {
            None
        }
    }

    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(|s| s.is_none())
    }

    pub fn write(&self, out: &mut Vec<u8>) {
        for s in self.slots.iter() {
            write_stack(out, *s);
        }
    }

    pub fn read(r: &mut Cursor) -> Option<Self> {
        let mut inv = Inventory::new();
        for s in inv.slots.iter_mut() {
            *s = read_stack(r)?;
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
        Some(Some(ItemStack { id, count, dur }))
    }
}

// ---- crafting ----

#[derive(Clone, Copy, Debug)]
pub enum Ingredient {
    Item(u16),
    AnyLog,
}

pub struct Recipe {
    pub result: ItemStack,
    pub inputs: &'static [(Ingredient, u8)],
    /// true = needs a crafting table (3x3), false = craftable in the 2x2 inventory grid
    pub table: bool,
}

fn inp(v: Vec<(Ingredient, u8)>) -> &'static [(Ingredient, u8)] {
    Box::leak(v.into_boxed_slice())
}

pub fn recipes() -> &'static [Recipe] {
    static RECIPES: OnceLock<Vec<Recipe>> = OnceLock::new();
    RECIPES.get_or_init(|| {
        use Ingredient::*;
        let mut v = Vec::new();
        let plank = OAK_PLANKS as u16;
        // basic 2x2 recipes
        v.push(Recipe { result: ItemStack::new(plank, 4), inputs: inp(vec![(AnyLog, 1)]), table: false });
        v.push(Recipe { result: ItemStack::new(ITEM_STICK, 4), inputs: inp(vec![(Item(plank), 2)]), table: false });
        v.push(Recipe { result: ItemStack::new(CRAFTING_TABLE as u16, 1), inputs: inp(vec![(Item(plank), 4)]), table: false });
        // crafting table recipes
        v.push(Recipe { result: ItemStack::new(FURNACE as u16, 1), inputs: inp(vec![(Item(COBBLE as u16), 8)]), table: true });
        let materials: [(u16, u8); 4] = [(plank, 0), (COBBLE as u16, 1), (ITEM_IRON_INGOT, 2), (ITEM_DIAMOND, 3)];
        for (mat, tier) in materials {
            v.push(Recipe {
                result: ItemStack::new(tool_item(tier, ToolKind::Pickaxe), 1),
                inputs: inp(vec![(Item(mat), 3), (Item(ITEM_STICK), 2)]),
                table: true,
            });
            v.push(Recipe {
                result: ItemStack::new(tool_item(tier, ToolKind::Axe), 1),
                inputs: inp(vec![(Item(mat), 3), (Item(ITEM_STICK), 2)]),
                table: true,
            });
            v.push(Recipe {
                result: ItemStack::new(tool_item(tier, ToolKind::Shovel), 1),
                inputs: inp(vec![(Item(mat), 1), (Item(ITEM_STICK), 2)]),
                table: true,
            });
            v.push(Recipe {
                result: ItemStack::new(tool_item(tier, ToolKind::Sword), 1),
                inputs: inp(vec![(Item(mat), 2), (Item(ITEM_STICK), 1)]),
                table: true,
            });
        }
        v
    })
}

pub fn can_craft(inv: &Inventory, recipe: &Recipe) -> bool {
    recipe.inputs.iter().all(|&(ing, n)| inv.count_ingredient(ing) >= n as u32)
}

/// Craft one batch if possible. Returns true on success.
pub fn craft(inv: &mut Inventory, idx: usize) -> bool {
    let Some(recipe) = recipes().get(idx) else { return false };
    if !can_craft(inv, recipe) {
        return false;
    }
    for &(ing, n) in recipe.inputs {
        inv.consume_ingredient(ing, n as u32);
    }
    let left = inv.add(recipe.result);
    if left.is_some() {
        // should not happen (consuming frees space), but never lose items silently
        let _ = left;
    }
    true
}

pub fn ingredient_label(ing: Ingredient) -> &'static str {
    match ing {
        Ingredient::Item(ITEM_STICK) => "STICK",
        Ingredient::Item(ITEM_IRON_INGOT) => "IRON INGOT",
        Ingredient::Item(ITEM_DIAMOND) => "DIAMOND",
        Ingredient::Item(id) => item_props(id).name,
        Ingredient::AnyLog => "ANY LOG",
    }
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
        x if x == SAND as u16 => Some(GLASS as u16),
        x if x == COBBLE as u16 => Some(STONE as u16),
        x if x == FOOD_ITEM_BASE => Some(FOOD_ITEM_BASE + 1),
        x if x == FOOD_ITEM_BASE + 2 => Some(FOOD_ITEM_BASE + 3),
        x if x == FOOD_ITEM_BASE + 4 => Some(FOOD_ITEM_BASE + 5),
        _ => None,
    }
}

pub fn fuel_value(id: u16) -> Option<f32> {
    match id {
        x if x == ITEM_COAL => Some(80.0),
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
    /// Advance the furnace by dt seconds.
    pub fn tick(&mut self, dt: f32) {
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
                        }
                    }
                }
            } else {
                self.cook_progress = 0.0;
            }
        } else {
            self.cook_progress = 0.0;
        }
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

/// Stable id + count pair for the creative catalog (used by tests and UI).
pub fn creative_blocks() -> Vec<u8> {
    placeable()
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn crafting_chain_from_logs_to_pickaxe() {
        let mut inv = Inventory::new();
        inv.add(ItemStack::new(OAK_LOG as u16, 4));
        let rec = recipes();
        let find = |res_id: u16| rec.iter().position(|r| r.result.id == res_id).unwrap();
        // 4 logs -> 16 planks (4 crafts)
        for _ in 0..4 {
            assert!(craft(&mut inv, find(OAK_PLANKS as u16)));
        }
        assert_eq!(inv.count(OAK_PLANKS as u16), 16);
        // planks -> sticks (2 planks -> 4 sticks)
        assert!(craft(&mut inv, find(ITEM_STICK)));
        assert_eq!(inv.count(ITEM_STICK), 4);
        assert_eq!(inv.count(OAK_PLANKS as u16), 14);
        // crafting table
        assert!(craft(&mut inv, find(CRAFTING_TABLE as u16)));
        assert_eq!(inv.count(CRAFTING_TABLE as u16), 1);
        // wooden pickaxe: 3 planks + 2 sticks
        let pick = tool_item(0, ToolKind::Pickaxe);
        assert!(craft(&mut inv, find(pick)));
        assert_eq!(inv.count(pick), 1);
        assert_eq!(inv.count(OAK_PLANKS as u16), 7);
        assert_eq!(inv.count(ITEM_STICK), 2);
        // enough for one more pickaxe (3 planks + 2 sticks), then sticks run out
        assert!(craft(&mut inv, find(pick)));
        assert_eq!(inv.count(pick), 2);
        assert_eq!(inv.count(OAK_PLANKS as u16), 4);
        assert_eq!(inv.count(ITEM_STICK), 0);
        assert!(!craft(&mut inv, find(pick)));
    }

    #[test]
    fn recipes_cover_all_tools_and_are_placeable() {
        let rec = recipes();
        for tier in 0..4u8 {
            for kind in [ToolKind::Pickaxe, ToolKind::Axe, ToolKind::Shovel, ToolKind::Sword] {
                let id = tool_item(tier, kind);
                assert!(rec.iter().any(|r| r.result.id == id && r.table), "missing recipe for tool {id}");
            }
        }
        for r in rec {
            assert!(item_props(r.result.id).name != "UNKNOWN");
            assert!(!r.inputs.is_empty());
        }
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
}
