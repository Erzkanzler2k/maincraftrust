// Villagers: village NPCs with professions, barter trades, daily AI, rays and a box mesh.

use std::collections::{HashMap as StdHashMap, VecDeque};
use std::f32::consts::{PI, TAU};

use glam::Vec3;

use crate::atlas::t;
use crate::block::*;
use crate::items::{
    self, Inventory, ItemStack, FOOD_ITEM_BASE, ITEM_BONE, ITEM_COAL, ITEM_DIAMOND, ITEM_GOLD_INGOT,
    ITEM_IRON_INGOT, ITEM_REDSTONE_DUST, ITEM_STRING, ITEM_STICK, ITEM_QUARTZ, TOOL_ITEM_BASE,
    ITEM_STRAWBERRY, ITEM_RUNE_FIRE, ITEM_BLANK_RUNE, ITEM_PET_WHISTLE, ITEM_RUNE_BLOOD,
};
use crate::mesh::{tile_uv, Vertex, CORNERS, FACE_SHADE, FLAT_UV, SIDE_UV};
use crate::mobs::{move_mob, Mob, MobKind};
use crate::noise::Rng;
use crate::player::Player;
use crate::world::{World, VILLAGE_HOUSES, WORLD_HEIGHT};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Profession {
    Farmer,
    Smith,
    Trader,
    Shepherd,
    Alchemist,
}

impl Profession {
    pub const ALL: [Profession; 5] = [
        Profession::Farmer,
        Profession::Smith,
        Profession::Trader,
        Profession::Shepherd,
        Profession::Alchemist,
    ];

    pub fn index(self) -> u8 {
        match self {
            Profession::Farmer => 0,
            Profession::Smith => 1,
            Profession::Trader => 2,
            Profession::Shepherd => 3,
            Profession::Alchemist => 4,
        }
    }

    pub fn from_index(i: u8) -> Option<Profession> {
        match i {
            0 => Some(Profession::Farmer),
            1 => Some(Profession::Smith),
            2 => Some(Profession::Trader),
            3 => Some(Profession::Shepherd),
            4 => Some(Profession::Alchemist),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Profession::Farmer => "FARMER",
            Profession::Smith => "SMITH",
            Profession::Trader => "TRADER",
            Profession::Shepherd => "SHEPHERD",
            Profession::Alchemist => "ALCHEMIST",
        }
    }
}

/// Trade tuning: per-offer use limits, demand-driven price growth and village reputation.
pub const MIN_TRADES_PER_OFFER: u8 = 4;
pub const MAX_TRADES_PER_OFFER: u8 = 8;
pub const RESTOCK_SECS: f32 = 120.0;
pub const MAX_DEMAND: u8 = 4;
pub const REP_CAP: i32 = 50;
pub const REP_TRADE_GAIN: i32 = 2;
pub const REP_HIT_LOSS: i32 = -10;
pub const REP_DISCOUNT: i32 = 20;
/// Second discount tier: prices drop by 2 (never below 1).
pub const REP_HONORED: i32 = 35;
pub const REP_REFUSE: i32 = -20;

/// Player-facing reputation tier label shown in the trade window.
pub fn reputation_tier(rep: i32) -> &'static str {
    if rep <= REP_REFUSE {
        "HOSTILE"
    } else if rep < 0 {
        "SUSPICIOUS"
    } else if rep < 10 {
        "NEUTRAL"
    } else if rep < REP_DISCOUNT {
        "FRIENDLY"
    } else if rep < REP_HONORED {
        "TRUSTED"
    } else {
        "HONORED"
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TradeError {
    NotEnough,
    OutOfStock,
    Refuses,
    NoOffer,
}

/// One barter deal: the player gives `give_count` of `give_id` and receives
/// `receive_count` of `receive_id`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TradeOffer {
    pub give_id: u16,
    pub give_count: u8,
    pub receive_id: u16,
    pub receive_count: u8,
}

impl TradeOffer {
    pub fn give_stack(&self) -> ItemStack {
        ItemStack::new(self.give_id, self.give_count)
    }

    pub fn receive_stack(&self) -> ItemStack {
        ItemStack::new(self.receive_id, self.receive_count)
    }

    /// "12x OAK PLANKS" style label for the UI.
    pub fn give_label(&self) -> String {
        format!("{}x {}", self.give_count, items::item_props(self.give_id).name)
    }

    pub fn receive_label(&self) -> String {
        format!("{}x {}", self.receive_count, items::item_props(self.receive_id).name)
    }
}

const fn off(give_id: u16, give_count: u8, receive_id: u16, receive_count: u8) -> TradeOffer {
    TradeOffer { give_id, give_count, receive_id, receive_count }
}

const FARMER_POOL: [TradeOffer; 6] = [
    off(OAK_PLANKS as u16, 12, FOOD_ITEM_BASE + 1, 3),
    off(COBBLE as u16, 8, FOOD_ITEM_BASE + 3, 2),
    off(ITEM_STICK, 16, FOOD_ITEM_BASE + 5, 4),
    off(OAK_LOG as u16, 8, FOOD_ITEM_BASE + 1, 4),
    off(ITEM_QUARTZ, 2, FOOD_ITEM_BASE + 1, 4),
    off(ITEM_STRAWBERRY, 6, ITEM_GOLD_INGOT, 1),
];

const SMITH_POOL: [TradeOffer; 6] = [
    off(ITEM_COAL, 6, ITEM_IRON_INGOT, 1),
    off(ITEM_IRON_INGOT, 4, TOOL_ITEM_BASE + 2 * 4 + 0, 1), // iron pickaxe
    off(ITEM_IRON_INGOT, 3, TOOL_ITEM_BASE + 2 * 4 + 3, 1), // iron sword
    off(ITEM_GOLD_INGOT, 4, ITEM_DIAMOND, 1),
    off(ITEM_REDSTONE_DUST, 12, ITEM_DIAMOND, 1),
    off(ITEM_DIAMOND, 2, ITEM_RUNE_FIRE, 1), // master smith sells a fire rune
];

const TRADER_POOL: [TradeOffer; 6] = [
    off(ITEM_STRING, 8, ITEM_IRON_INGOT, 1),
    off(ITEM_BONE, 6, ITEM_GOLD_INGOT, 1),
    off(COBBLE as u16, 24, GLASS as u16, 4),
    off(ITEM_GOLD_INGOT, 1, GLASS as u16, 8),
    off(GLOWSTONE as u16, 2, ITEM_GOLD_INGOT, 2),
    off(ITEM_GOLD_INGOT, 2, ITEM_BLANK_RUNE, 2),
];

const SHEPHERD_POOL: [TradeOffer; 6] = [
    off(ITEM_STRING, 6, WOOL_WHITE as u16, 2),
    off(WOOL_WHITE as u16, 4, FOOD_ITEM_BASE + 5, 2),
    off(OAK_PLANKS as u16, 8, WOOL_WHITE as u16, 3),
    off(WOOL_WHITE as u16, 6, ITEM_STICK, 4),
    off(ITEM_REDSTONE_DUST, 6, (WOOL_WHITE + 1) as u16, 4), // red wool
    off(WOOL_WHITE as u16, 3, ITEM_PET_WHISTLE, 1),
];

const ALCHEMIST_POOL: [TradeOffer; 6] = [
    off(ITEM_QUARTZ, 2, ITEM_REDSTONE_DUST, 4),
    off(GLASS as u16, 8, GLOWSTONE as u16, 2),
    off(ITEM_GOLD_INGOT, 2, ITEM_QUARTZ, 6),
    off(OBSIDIAN as u16, 2, ITEM_QUARTZ, 4),
    off(ITEM_REDSTONE_DUST, 8, GLASS as u16, 4),
    off(ITEM_REDSTONE_DUST, 8, ITEM_RUNE_BLOOD, 1),
];

pub fn pool(p: Profession) -> &'static [TradeOffer] {
    match p {
        Profession::Farmer => &FARMER_POOL,
        Profession::Smith => &SMITH_POOL,
        Profession::Trader => &TRADER_POOL,
        Profession::Shepherd => &SHEPHERD_POOL,
        Profession::Alchemist => &ALCHEMIST_POOL,
    }
}

/// One offer with its per-villager usage counters and accumulated demand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OfferState {
    pub offer: TradeOffer,
    pub uses: u8,
    pub max_uses: u8,
    pub demand: u8,
}

impl OfferState {
    pub fn exhausted(&self) -> bool {
        self.uses >= self.max_uses
    }

    pub fn uses_left(&self) -> u8 {
        self.max_uses.saturating_sub(self.uses)
    }

    /// Price after demand growth and the reputation discount (never below 1).
    pub fn effective_offer(&self, reputation: i32) -> TradeOffer {
        let mut give = self.offer.give_count as i32 + self.demand as i32;
        if reputation >= REP_HONORED {
            give -= 2;
        } else if reputation >= REP_DISCOUNT {
            give -= 1;
        }
        let max_give = self.offer.give_count as i32 + MAX_DEMAND as i32;
        TradeOffer {
            give_id: self.offer.give_id,
            give_count: give.clamp(1, max_give) as u8,
            receive_id: self.offer.receive_id,
            receive_count: self.offer.receive_count,
        }
    }

    /// Record a successful trade: one use spent, demand grows every second trade (cap 4).
    pub fn record_trade(&mut self) {
        self.uses = self.uses.saturating_add(1);
        if self.uses % 2 == 0 {
            self.demand = (self.demand + 1).min(MAX_DEMAND);
        }
    }

    pub fn restock(&mut self) {
        self.uses = 0;
        self.demand = 0;
    }
}

/// Deterministic 3-of-6 offer set for a villager with 4..=8 uses per offer.
pub fn trades_for(p: Profession, village_hash: u32, index: u8) -> Vec<OfferState> {
    let mut rng = Rng::new(((village_hash as u64) << 16) ^ ((index as u64) << 8) ^ 0x7_2ade_5eed);
    let pl = pool(p);
    let mut idxs: Vec<usize> = (0..pl.len()).collect();
    for i in 0..3.min(idxs.len()) {
        let j = i + rng.int((idxs.len() - i) as i32) as usize;
        idxs.swap(i, j);
    }
    idxs.truncate(3);
    idxs.iter()
        .map(|&i| {
            let max_uses = MIN_TRADES_PER_OFFER
                + rng.int((MAX_TRADES_PER_OFFER - MIN_TRADES_PER_OFFER + 1) as i32) as u8;
            OfferState { offer: pl[i], uses: 0, max_uses, demand: 0 }
        })
        .collect()
}

/// Player-facing trade result: `Ok(leftover)` where leftover is whatever did not fit into the
/// inventory (caller drops it), `Err` means the player could not pay and nothing changed.
pub fn try_trade(inv: &mut Inventory, offer: &TradeOffer) -> Result<Option<ItemStack>, ()> {
    if inv.count(offer.give_id) < offer.give_count as u32 {
        return Err(());
    }
    inv.remove_item(offer.give_id, offer.give_count as u32);
    Ok(inv.add(offer.receive_stack()))
}

/// Autonomous simulation tuning.
pub const HUNGER_DRAIN: f32 = 0.06;
pub const EAT_THRESHOLD: f32 = 15.0;
pub const EAT_RESTORE: f32 = 6.0;
pub const CHILD_GROW_SECS: f32 = 90.0;
pub const MAX_BUILT_HOUSES: u32 = 3;
pub const MAX_EXTRA_VILLAGERS: u32 = 20;
pub const BIRTH_FOOD: u32 = 10;
pub const BIRTH_COOLDOWN: f32 = 30.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WorkTask {
    Idle,
    Harvest,
    Chop,
    Quarry,
    Tend,
    Herbs,
    Smelt,
    Build,
}

#[derive(Clone)]
pub struct Villager {
    /// region cell of the home village (identity for spawn/despawn bookkeeping)
    pub village: (i32, i32),
    pub index: u8,
    pub profession: Profession,
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub health: f32,
    pub on_ground: bool,
    pub home: Vec3,
    pub center: Vec3,
    pub wander_timer: f32,
    pub wander_dir: Vec3,
    pub walking: bool,
    pub walk_phase: f32,
    pub hurt_timer: f32,
    pub flee_timer: f32,
    pub flee_from: Vec3,
    pub ambient_timer: f32,
    /// seconds left burning after lava contact (not saved)
    pub burning: f32,
    pub burn_tick: f32,
    /// seconds until all offers restock once any of them is exhausted (0 = inactive)
    pub restock_timer: f32,
    pub trades: Vec<OfferState>,
    // ---- autonomous simulation (transient, except persistence via world maps) ----
    pub hunger: f32,
    pub age: f32,
    pub child: bool,
    pub tool: Option<ItemStack>,
    pub attack_cd: f32,
    pub work_cd: f32,
    pub think_timer: f32,
    pub task: WorkTask,
    pub work_block: Option<(i32, i32, i32)>,
    pub work_pos: Option<Vec3>,
    pub replant: Option<(i32, i32, i32, u8)>,
    pub detour_timer: f32,
    pub detour_dir: Vec3,
    pub path: Vec<(i32, i32)>,
    pub path_idx: usize,
}

pub const VILLAGER_MAX_HP: f32 = 20.0;
pub const VILLAGER_HALF_WIDTH: f32 = 0.3;
pub const VILLAGER_HEIGHT: f32 = 1.86;

/// Tool kind (0 pickaxe, 1 axe, 2 shovel, 3 sword) each profession starts with.
fn starter_tool_kind(p: Profession) -> u8 {
    match p {
        Profession::Farmer => 2,
        Profession::Smith => 0,
        Profession::Trader => 1,
        Profession::Shepherd => 3,
        Profession::Alchemist => 3,
    }
}

fn starter_tool_id(p: Profession) -> u16 {
    TOOL_ITEM_BASE + starter_tool_kind(p) as u16
}

impl Villager {
    pub fn new(village: (i32, i32), index: u8, profession: Profession, pos: Vec3, home: Vec3, center: Vec3, village_hash: u32) -> Self {
        let mut rng = Rng::new(((village_hash as u64) << 24) ^ ((index as u64) << 12) ^ 0x5649_4c4c);
        Self {
            village,
            index,
            profession,
            pos,
            vel: Vec3::ZERO,
            yaw: rng.range(0.0, TAU),
            health: VILLAGER_MAX_HP,
            on_ground: false,
            home,
            center,
            wander_timer: 1.0 + rng.f32() * 3.0,
            wander_dir: Vec3::ZERO,
            walking: false,
            walk_phase: 0.0,
            hurt_timer: 0.0,
            flee_timer: 0.0,
            flee_from: Vec3::ZERO,
            ambient_timer: 4.0 + rng.f32() * 8.0,
            burning: 0.0,
            burn_tick: 0.0,
            restock_timer: 0.0,
            trades: trades_for(profession, village_hash, index),
            hunger: 18.0,
            age: 0.0,
            child: false,
            tool: Some(ItemStack::new(starter_tool_id(profession), 1)),
            attack_cd: 0.0,
            work_cd: 0.0,
            think_timer: 0.5 + rng.f32() * 1.8,
            task: WorkTask::Idle,
            work_block: None,
            work_pos: None,
            replant: None,
            detour_timer: 0.0,
            detour_dir: Vec3::ZERO,
            path: Vec::new(),
            path_idx: 0,
        }
    }

    /// Newborn child: slower, weaker, no tool; grows into an adult after CHILD_GROW_SECS.
    pub fn new_child(village: (i32, i32), index: u8, profession: Profession, pos: Vec3, center: Vec3, village_hash: u32) -> Self {
        let mut v = Self::new(village, index, profession, pos, pos, center, village_hash);
        v.child = true;
        v.age = 0.0;
        v.health = 12.0;
        v.hunger = 16.0;
        v.tool = None;
        v.think_timer = 1.0;
        v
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

    pub fn any_exhausted(&self) -> bool {
        self.trades.iter().any(|o| o.exhausted())
    }

    /// Trade offer `idx` with the current reputation: checks refusal, stock and payment,
    /// consumes the given items, grants the reward and records the trade on the offer.
    pub fn try_trade(&mut self, idx: usize, reputation: i32, inv: &mut Inventory) -> Result<Option<ItemStack>, TradeError> {
        if reputation <= REP_REFUSE {
            return Err(TradeError::Refuses);
        }
        let Some(st) = self.trades.get(idx).copied() else {
            return Err(TradeError::NoOffer);
        };
        if st.exhausted() {
            return Err(TradeError::OutOfStock);
        }
        let eff = st.effective_offer(reputation);
        let left = try_trade(inv, &eff).map_err(|()| TradeError::NotEnough)?;
        self.trades[idx].record_trade();
        Ok(left)
    }

    pub fn hurt(&mut self, amount: f32, from: Vec3) {
        self.health -= amount;
        self.hurt_timer = 0.35;
        self.flee_timer = 6.0;
        self.flee_from = from;
    }
}

/// Everything needed to (re)create a village's inhabitants.
pub struct VillagePlan {
    pub key: (i32, i32),
    pub center: Vec3,
    pub villagers: Vec<Villager>,
}

/// Deterministic village inhabitants for region cell (rx, rz): four villagers at the first
/// four house doorsteps, each with a distinct profession and their own trade set.
pub fn village_plan(world: &World, rx: i32, rz: i32) -> Option<VillagePlan> {
    let (wx, wz, hv) = world.village_site(rx, rz)?;
    let cy = world.column_info(wx, wz).height as f32 + 1.02;
    let center = Vec3::new(wx as f32 + 0.5, cy, wz as f32 + 0.5);
    let steps = world.village_doorsteps(wx, wz);
    let prof_base = ((hv >> 12) % 5) as u8;
    let mut villagers = Vec::new();
    for i in 0..5usize {
        let (dx, dz) = steps[i % steps.len()];
        let gy = world.column_info(dx, dz).height as f32 + 1.02;
        let pos = Vec3::new(dx as f32 + 0.5, gy, dz as f32 + 0.5);
        let prof = Profession::from_index((prof_base + i as u8) % 5).unwrap();
        villagers.push(Villager::new((rx, rz), i as u8, prof, pos, pos, center, hv));
    }
    // extra villagers born through the autonomous simulation (persisted count)
    let extra = world.village_extra.get(&(rx, rz)).copied().unwrap_or(0).min(MAX_EXTRA_VILLAGERS);
    for k in 0..extra as usize {
        let idx = 5 + k as u8;
        let prof = Profession::from_index((((hv >> 8) + idx as u32) % 5) as u8).unwrap_or(Profession::Farmer);
        let (dx, dz) = steps[(k + 1) % steps.len()];
        let gy = world.column_info(dx, dz).height as f32 + 1.02;
        let pos = Vec3::new(dx as f32 + 0.5, gy, dz as f32 + 0.5);
        villagers.push(Villager::new((rx, rz), idx, prof, pos, pos, center, hv));
    }
    Some(VillagePlan { key: (rx, rz), center, villagers })
}

#[derive(Default, Clone, Debug)]
pub struct VillagerEvents {
    pub hurt: Vec<Vec3>,
    pub killed: Vec<Vec3>,
    pub ambient: Vec<Vec3>,
}

fn tool_tier(v: &Villager) -> u8 {
    v.tool.and_then(|s| items::tool_info(s.id)).map(|(_, t)| t).unwrap_or(0)
}

fn use_tool(v: &mut Villager) {
    let mut broke = false;
    if let Some(s) = v.tool.as_mut() {
        if s.dur > 0 {
            s.dur -= 1;
            broke = s.dur == 0;
        }
    }
    if broke {
        v.tool = None;
    }
}

fn maintain_tool(world: &mut World, v: &mut Villager) {
    if v.child || v.work_cd > 0.0 {
        return;
    }
    let max_dur = v
        .tool
        .and_then(|s| items::tool_info(s.id))
        .map(|(_, t)| items::TIER_DURABILITY[t as usize] as u16)
        .unwrap_or(0);
    let needs_new = v.tool.is_none();
    let needs_repair = v.tool.map_or(false, |s| max_dur > 0 && s.dur < max_dur / 2);
    if !needs_new && !needs_repair {
        return;
    }
    let kind = starter_tool_kind(v.profession);
    let st = world.village_stock_mut(v.village);
    if needs_new {
        let tier = if st.iron >= 2 {
            st.iron -= 2;
            2u8
        } else if st.cobble >= 2 {
            st.cobble -= 2;
            1u8
        } else if st.planks >= 2 {
            st.planks -= 2;
            0u8
        } else {
            return;
        };
        v.tool = Some(ItemStack::new(TOOL_ITEM_BASE + tier as u16 * 4 + kind as u16, 1));
        v.work_cd = v.work_cd.max(0.5);
    } else {
        let tier = tool_tier(v);
        let paid = match tier {
            0 => {
                if st.planks >= 1 {
                    st.planks -= 1;
                    true
                } else {
                    false
                }
            }
            1 => {
                if st.cobble >= 1 {
                    st.cobble -= 1;
                    true
                } else {
                    false
                }
            }
            _ => {
                if st.iron >= 1 {
                    st.iron -= 1;
                    true
                } else {
                    false
                }
            }
        };
        if paid {
            if let Some(s) = v.tool.as_mut() {
                s.dur = max_dur;
            }
            v.work_cd = v.work_cd.max(0.4);
        }
    }
}

fn is_log_block(b: u8) -> bool {
    matches!(b, OAK_LOG | BIRCH_LOG | CHERRY_LOG | JUNGLE_LOG)
}

fn is_leaf_block(b: u8) -> bool {
    matches!(b, OAK_LEAVES | BIRCH_LEAVES | CHERRY_LEAVES | JUNGLE_LEAVES | ACACIA_LEAVES)
}

fn has_leaf_near(world: &World, x: i32, y: i32, z: i32) -> bool {
    let mut found = false;
    'scan: for dy in -2..=2i32 {
        for dz in -2..=2i32 {
            for dx in -2..=2i32 {
                if is_leaf_block(world.get_block(x + dx, y + dy, z + dz)) {
                    found = true;
                    break 'scan;
                }
            }
        }
    }
    found
}

fn dist_flat(ax: f32, az: f32, bx: f32, bz: f32) -> f32 {
    let dx = ax - bx;
    let dz = az - bz;
    (dx * dx + dz * dz).sqrt()
}

/// Crop on the village farm plot (offset +11,+4 from the well) that is ready to harvest.
fn find_crop(world: &World, center: Vec3, from: Vec3) -> Option<(i32, i32, i32, u8)> {
    let ccx = center.x.floor() as i32;
    let ccz = center.z.floor() as i32;
    let fx = ccx + 11;
    let fz = ccz + 4;
    let mut max_h = 0;
    for dz in 0..5 {
        for dx in 0..5 {
            max_h = max_h.max(world.column_info(fx + dx, fz + dz).height);
        }
    }
    let mut best: Option<(i32, i32, i32, u8, f32)> = None;
    for dz in 0..5 {
        for dx in 0..5 {
            let (x, z) = (fx + dx, fz + dz);
            for y in (max_h - 1).max(1)..=(max_h + 4).min(WORLD_HEIGHT as i32 - 1) {
                let b = world.get_block(x, y, z);
                if (b == DANDELION || b == DRY_GRASS) && world.get_block(x, y - 1, z) == FARMLAND {
                    let d = dist_flat(x as f32 + 0.5, z as f32 + 0.5, from.x, from.z);
                    if best.map_or(true, |(_, _, _, _, bd)| d < bd) {
                        best = Some((x, y, z, b, d));
                    }
                }
            }
        }
    }
    best.map(|(x, y, z, b, _)| (x, y, z, b))
}

/// Nearest wild tree log (with leaves nearby) around the village centre, outside buildings.
fn find_tree(world: &World, cx: i32, cz: i32, from: Vec3) -> Option<(i32, i32, i32)> {
    let off = ((cx as u32).wrapping_mul(31) ^ cz as u32) % 1000;
    let mut best: Option<(i32, i32, i32, f32)> = None;
    for &rad in &[10.0f32, 14.0, 18.0] {
        for k in 0..24u32 {
            let ang = off as f32 * 0.006 + k as f32 * TAU / 24.0;
            let x = cx + (ang.cos() * rad).round() as i32;
            let z = cz + (ang.sin() * rad).round() as i32;
            if !world.is_loaded(x, z) {
                continue;
            }
            let h = world.column_info(x, z).height;
            for y in (h + 1)..=(h + 10).min(WORLD_HEIGHT as i32 - 1) {
                let b = world.get_block(x, y, z);
                if is_log_block(b) && has_leaf_near(world, x, y, z) {
                    let d = dist_flat(x as f32 + 0.5, z as f32 + 0.5, from.x, from.z);
                    if best.map_or(true, |(_, _, _, bd)| d < bd) {
                        best = Some((x, y, z, d));
                    }
                    break;
                }
            }
        }
    }
    best.map(|(x, y, z, _)| (x, y, z))
}

/// Shallow natural stone/coal/iron block around the village for the Smith to quarry.
fn find_quarry(world: &World, cx: i32, cz: i32, from: Vec3) -> Option<(i32, i32, i32)> {
    let off = ((cz as u32).wrapping_mul(17) ^ cx as u32) % 1000;
    let mut best: Option<(i32, i32, i32, f32)> = None;
    for &rad in &[11.0f32, 14.0, 17.0] {
        for k in 0..16u32 {
            let ang = off as f32 * 0.005 + k as f32 * TAU / 16.0;
            let x = cx + (ang.cos() * rad).round() as i32;
            let z = cz + (ang.sin() * rad).round() as i32;
            if !world.is_loaded(x, z) {
                continue;
            }
            let h = world.column_info(x, z).height;
            for y in ((h - 1).max(2)..=h).rev().chain(((h - 9).max(2)..(h - 1)).rev()) {
                let b = world.get_block(x, y, z);
                if matches!(b, STONE | COAL_ORE | IRON_ORE) {
                    let d = dist_flat(x as f32 + 0.5, z as f32 + 0.5, from.x, from.z);
                    if best.map_or(true, |(_, _, _, bd)| d < bd) {
                        best = Some((x, y, z, d));
                    }
                    break;
                }
            }
        }
    }
    best.map(|(x, y, z, _)| (x, y, z))
}

/// Wild mushroom or flower around the village for the Alchemist (never farms' crops).
fn find_herb(world: &World, cx: i32, cz: i32, from: Vec3) -> Option<(i32, i32, i32)> {
    let off = ((cx as u32).wrapping_mul(13) ^ cz as u32) % 1000;
    let mut best: Option<(i32, i32, i32, f32)> = None;
    for &rad in &[6.0f32, 10.0, 14.0] {
        for k in 0..16u32 {
            let ang = off as f32 * 0.007 + k as f32 * TAU / 16.0;
            let x = cx + (ang.cos() * rad).round() as i32;
            let z = cz + (ang.sin() * rad).round() as i32;
            if !world.is_loaded(x, z) {
                continue;
            }
            let h = world.column_info(x, z).height;
            for y in (h + 1)..=(h + 4).min(WORLD_HEIGHT as i32 - 1) {
                let b = world.get_block(x, y, z);
                let is_herb = matches!(b, GLOW_MUSHROOM | CAVE_MUSHROOM)
                    || (b == DANDELION && world.get_block(x, y - 1, z) != FARMLAND);
                if is_herb {
                    let d = dist_flat(x as f32 + 0.5, z as f32 + 0.5, from.x, from.z);
                    if best.map_or(true, |(_, _, _, bd)| d < bd) {
                        best = Some((x, y, z, d));
                    }
                    break;
                }
            }
        }
    }
    best.map(|(x, y, z, _)| (x, y, z))
}

/// Plan a 5x5 villager-built cottage on a free spot around the village centre. Blocks are
/// returned in reverse build order so `pop()` yields the next block to place.
fn make_house_plan(world: &World, cx: i32, cz: i32, seed: u32, ordinal: u32) -> Option<Vec<(i32, i32, i32, u8)>> {
    let base_ang = (seed % 628) as f32 * 0.01;
    for k in 0..24u32 {
        let ang = base_ang + (k as f32 + ordinal as f32 * 1.7) * TAU / 24.0;
        let rad = 15.5 + ((k + ordinal) % 3) as f32 * 1.4;
        let hx = cx + (ang.cos() * rad).round() as i32;
        let hz = cz + (ang.sin() * rad).round() as i32;
        let mut max_h = i32::MIN;
        let mut min_h = i32::MAX;
        let mut heights = [[0i32; 5]; 5];
        let mut ok = true;
        'cols: for dz in -2..=2i32 {
            for dx in -2..=2i32 {
                let x = hx + dx;
                let z = hz + dz;
                if !world.is_loaded(x, z) {
                    ok = false;
                    break 'cols;
                }
                let c = world.column_info(x, z);
                if c.height <= crate::world::SEA_LEVEL + 1 || c.height > WORLD_HEIGHT as i32 - 12 {
                    ok = false;
                    break 'cols;
                }
                heights[(dz + 2) as usize][(dx + 2) as usize] = c.height;
                max_h = max_h.max(c.height);
                min_h = min_h.min(c.height);
                let top = world.get_block(x, c.height, z);
                if !is_solid(top) || matches!(top, GRAVEL | FARMLAND) || is_liquid(top) {
                    ok = false;
                    break 'cols;
                }
                for y in (c.height + 1)..=(c.height + 3).min(WORLD_HEIGHT as i32 - 1) {
                    let b = world.get_block(x, y, z);
                    // natural vegetation/trees can be cleared; anything built stays protected
                    if !(b == AIR || is_plant(b) || is_leaf_block(b) || is_log_block(b)) {
                        ok = false;
                        break 'cols;
                    }
                }
            }
        }
        if !ok || max_h - min_h > 2 {
            continue;
        }
        let fx = cx - hx;
        let fz = cz - hz;
        let door_side = if fx.abs() >= fz.abs() {
            if fx >= 0 { 1i32 } else { 0i32 }
        } else if fz >= 0 {
            3i32
        } else {
            2i32
        };
        let fy = max_h;
        let mut blocks: Vec<(i32, i32, i32, u8)> = Vec::new();
        // foundation fill + cobble floor
        for dz in -2..=2i32 {
            for dx in -2..=2i32 {
                let x = hx + dx;
                let z = hz + dz;
                let g = heights[(dz + 2) as usize][(dx + 2) as usize];
                for y in (g + 1)..fy {
                    blocks.push((x, y, z, COBBLE));
                }
                blocks.push((x, fy, z, COBBLE));
            }
        }
        // 2-high plank walls with a 1x2 door opening toward the village centre
        for level in 1..=2i32 {
            for dz in -2..=2i32 {
                for dx in -2..=2i32 {
                    if dx.abs() != 2 && dz.abs() != 2 {
                        continue;
                    }
                    let door_cell = match door_side {
                        0 => dx == -2 && dz == 0,
                        1 => dx == 2 && dz == 0,
                        2 => dz == -2 && dx == 0,
                        _ => dz == 2 && dx == 0,
                    };
                    if door_cell {
                        continue;
                    }
                    blocks.push((hx + dx, fy + level, hz + dz, OAK_PLANKS));
                }
            }
        }
        // flat plank roof
        for dz in -2..=2i32 {
            for dx in -2..=2i32 {
                blocks.push((hx + dx, fy + 3, hz + dz, OAK_PLANKS));
            }
        }
        // clearing vegetation/trees above the site happens before placing the house
        let mut clear: Vec<(i32, i32, i32, u8)> = Vec::new();
        for dz in -2..=2i32 {
            for dx in -2..=2i32 {
                let x = hx + dx;
                let z = hz + dz;
                let g = heights[(dz + 2) as usize][(dx + 2) as usize];
                for y in (g + 1)..=(fy + 6).min(WORLD_HEIGHT as i32 - 1) {
                    let b = world.get_block(x, y, z);
                    if is_plant(b) || is_leaf_block(b) || is_log_block(b) {
                        clear.push((x, y, z, AIR));
                    }
                }
            }
        }
        clear.extend(blocks);
        blocks = clear;
        blocks.reverse();
        return Some(blocks);
    }
    None
}


fn task_reach(t: WorkTask) -> f32 {
    match t {
        WorkTask::Tend => 2.2,
        WorkTask::Build => 4.0,
        WorkTask::Chop => 3.0,
        WorkTask::Quarry => 2.6,
        _ => 2.4,
    }
}

/// Height at which a villager can stand at (x, z) near reference height `ref_y`, or None if
/// the cell is blocked (wall, tree trunk, water...).
fn stand_y(world: &World, x: i32, z: i32, ref_y: i32) -> Option<i32> {
    for delta in [0i32, 1, -1, 2, -2, 3, -3, 4, -4] {
        let y = ref_y + delta;
        if y < 2 || y >= WORLD_HEIGHT as i32 - 2 {
            continue;
        }
        let feet = world.get_block(x, y, z);
        let head = world.get_block(x, y + 1, z);
        let below = world.get_block(x, y - 1, z);
        // villagers shoulder through foliage (leaves are broken as they walk, see update_villagers)
        let pass = |b: u8| b == AIR || is_plant(b) || is_leaf_block(b);
        if pass(feet) && pass(head) && is_solid(below) && !is_leaf_block(below) && !is_liquid(below) && !is_water(feet) && !is_water(head) {
            return Some(y);
        }
    }
    None
}

/// Breadth-first path on the local block grid from `from` to any standable cell within
/// `goal_radius` of `to`. Returns waypoint cells excluding the start.
fn find_path(world: &World, from: Vec3, to: Vec3, goal_radius: f32) -> Vec<(i32, i32)> {
    let sx = from.x.floor() as i32;
    let sz = from.z.floor() as i32;
    let gx = to.x.floor() as i32;
    let gz = to.z.floor() as i32;
    let ref_y = from.y.floor() as i32;
    let Some(sy) = stand_y(world, sx, sz, ref_y) else { return Vec::new() };
    if dist_flat(sx as f32 + 0.5, sz as f32 + 0.5, to.x, to.z) <= goal_radius {
        return Vec::new();
    }
    let min_x = sx.min(gx) - 14;
    let max_x = sx.max(gx) + 14;
    let min_z = sz.min(gz) - 14;
    let max_z = sz.max(gz) + 14;
    let mut prev: StdHashMap<(i32, i32), (i32, i32)> = StdHashMap::new();
    let mut visited: StdHashMap<(i32, i32), i32> = StdHashMap::new();
    let mut q: VecDeque<(i32, i32, i32)> = VecDeque::new();
    visited.insert((sx, sz), sy);
    q.push_back((sx, sz, sy));
    let mut goal: Option<(i32, i32)> = None;
    while let Some((x, z, y)) = q.pop_front() {
        if dist_flat(x as f32 + 0.5, z as f32 + 0.5, to.x, to.z) <= goal_radius {
            goal = Some((x, z));
            break;
        }
        if visited.len() > 3500 {
            break;
        }
        for (dx, dz) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
            let nx = x + dx;
            let nz = z + dz;
            if nx < min_x || nx > max_x || nz < min_z || nz > max_z {
                continue;
            }
            if visited.contains_key(&(nx, nz)) {
                continue;
            }
            let Some(ny) = stand_y(world, nx, nz, y) else { continue };
            if (ny - y).abs() > 1 {
                continue;
            }
            visited.insert((nx, nz), ny);
            prev.insert((nx, nz), (x, z));
            q.push_back((nx, nz, ny));
        }
    }
    let Some(mut cur) = goal else { return Vec::new() };
    let mut cells = Vec::new();
    let mut guard = 0;
    while cur != (sx, sz) && guard < 4000 {
        guard += 1;
        cells.push(cur);
        let Some(&p) = prev.get(&cur) else { break };
        cur = p;
    }
    cells.reverse();
    cells
}

fn choose_task(world: &mut World, v: &mut Villager, sheep_positions: &[Vec3]) {
    v.task = WorkTask::Idle;
    v.work_block = None;
    v.work_pos = None;
    if v.child {
        return;
    }
    let cx = v.center.x.floor() as i32;
    let cz = v.center.z.floor() as i32;
    match v.profession {
        Profession::Farmer => {
            if let Some((x, y, z, _)) = find_crop(world, v.center, v.pos) {
                v.task = WorkTask::Harvest;
                v.work_block = Some((x, y, z));
                v.work_pos = Some(Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5));
            }
        }
        Profession::Trader => {
            if let Some(&(x, y, z, _)) = world.village_blueprints.get(&v.village).and_then(|b| b.last()) {
                v.task = WorkTask::Build;
                v.work_block = Some((x, y, z));
                v.work_pos = Some(Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5));
                return;
            }
            if let Some((x, y, z)) = find_tree(world, cx, cz, v.pos) {
                v.task = WorkTask::Chop;
                v.work_block = Some((x, y, z));
                v.work_pos = Some(Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5));
            }
        }
        Profession::Smith => {
            let can_smelt = {
                let st = world.village_stock_mut(v.village);
                st.iron_ore > 0 && st.coal > 0
            };
            if can_smelt {
                v.task = WorkTask::Smelt;
                v.work_pos = Some(v.center);
            } else if let Some((x, y, z)) = find_quarry(world, cx, cz, v.pos) {
                v.task = WorkTask::Quarry;
                v.work_block = Some((x, y, z));
                v.work_pos = Some(Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5));
            }
        }
        Profession::Shepherd => {
            let mut best: Option<(Vec3, f32)> = None;
            for &p in sheep_positions {
                if dist_flat(p.x, p.z, v.center.x, v.center.z) > 22.0 {
                    continue;
                }
                let d = dist_flat(p.x, p.z, v.pos.x, v.pos.z);
                if best.map_or(true, |(_, bd)| d < bd) {
                    best = Some((p, d));
                }
            }
            if let Some((p, _)) = best {
                v.task = WorkTask::Tend;
                v.work_pos = Some(p);
            }
        }
        Profession::Alchemist => {
            if let Some((x, y, z)) = find_herb(world, cx, cz, v.pos) {
                v.task = WorkTask::Herbs;
                v.work_block = Some((x, y, z));
                v.work_pos = Some(Vec3::new(x as f32 + 0.5, y as f32, z as f32 + 0.5));
            }
        }
    }
}

fn finish_task(v: &mut Villager) {
    v.task = WorkTask::Idle;
    v.work_block = None;
    v.work_pos = None;
    v.path.clear();
    v.path_idx = 0;
    v.think_timer = v.think_timer.min(0.35);
}

fn do_task(world: &mut World, v: &mut Villager) {
    match v.task {
        WorkTask::Harvest => {
            if let Some((x, y, z)) = v.work_block {
                let b = world.get_block(x, y, z);
                if b == DANDELION || b == DRY_GRASS {
                    world.set_block(x, y, z, AIR);
                    let st = world.village_stock_mut(v.village);
                    st.food += 2;
                    v.replant = Some((x, y, z, b));
                    v.work_cd = 1.4;
                    use_tool(v);
                }
            }
            finish_task(v);
        }
        WorkTask::Chop => {
            if let Some((x, y, z)) = v.work_block {
                if is_log_block(world.get_block(x, y, z)) {
                    world.set_block(x, y, z, AIR);
                    let st = world.village_stock_mut(v.village);
                    st.wood += 1;
                    v.work_cd = 1.0;
                    use_tool(v);
                }
            }
            finish_task(v);
        }
        WorkTask::Quarry => {
            if let Some((x, y, z)) = v.work_block {
                let b = world.get_block(x, y, z);
                if matches!(b, STONE | COAL_ORE | IRON_ORE) {
                    world.set_block(x, y, z, AIR);
                    let st = world.village_stock_mut(v.village);
                    match b {
                        COAL_ORE => st.coal += 1,
                        IRON_ORE => st.iron_ore += 1,
                        _ => st.cobble += 2,
                    }
                    v.work_cd = 1.0;
                    use_tool(v);
                }
            }
            finish_task(v);
        }
        WorkTask::Tend => {
            let st = world.village_stock_mut(v.village);
            st.wool += 1;
            v.work_cd = 8.0;
            finish_task(v);
        }
        WorkTask::Herbs => {
            if let Some((x, y, z)) = v.work_block {
                let b = world.get_block(x, y, z);
                let is_herb = matches!(b, GLOW_MUSHROOM | CAVE_MUSHROOM)
                    || (b == DANDELION && world.get_block(x, y - 1, z) != FARMLAND);
                if is_herb {
                    world.set_block(x, y, z, AIR);
                    let st = world.village_stock_mut(v.village);
                    st.herbs += 1;
                    v.work_cd = 1.2;
                }
            }
            finish_task(v);
        }
        WorkTask::Smelt => {
            let st = world.village_stock_mut(v.village);
            if st.iron_ore > 0 && st.coal > 0 {
                st.iron_ore -= 1;
                st.coal -= 1;
                st.iron += 1;
                v.work_cd = 4.0;
            }
            finish_task(v);
        }
        WorkTask::Build => {
            let next = world.village_blueprints.get_mut(&v.village).and_then(|bp| bp.pop());
            if let Some((x, y, z, id)) = next {
                if world.get_block(x, y, z) != id {
                    world.set_block(x, y, z, id);
                }
                v.work_cd = 0.30;
                use_tool(v);
                let empty = world.village_blueprints.get(&v.village).map_or(true, |b| b.is_empty());
                if empty {
                    world.village_blueprints.remove(&v.village);
                    let c = world.village_built.entry(v.village).or_insert(0);
                    *c = c.saturating_add(1);
                    finish_task(v);
                    v.think_timer = 0.5;
                } else if let Some(&(nx, ny, nz, _)) = world.village_blueprints.get(&v.village).and_then(|b| b.last()) {
                    v.work_block = Some((nx, ny, nz));
                    let wp = Vec3::new(nx as f32 + 0.5, ny as f32, nz as f32 + 0.5);
                    v.work_pos = Some(wp);
                    if dist_flat(wp.x, wp.z, v.pos.x, v.pos.z) > task_reach(WorkTask::Build) - 0.4 {
                        v.path = find_path(world, v.pos, wp, 3.0);
                        v.path_idx = 0;
                    } else {
                        v.path.clear();
                        v.path_idx = 0;
                    }
                }
            } else {
                finish_task(v);
            }
        }
        WorkTask::Idle => {}
    }
}

/// Advance all villagers: autonomous daily life — needs (hunger, eating, regeneration, tool
/// crafting/repair), profession work (farming, woodcutting, quarrying, smelting, shepherding,
/// herbs, building), combat, children and village-level housing + births — plus the original
/// wander/home/flee/restock/zombie-bite behaviour.
pub fn update_villagers(world: &mut World, villagers: &mut Vec<Villager>, mobs: &mut [Mob], player: &Player, dt: f32, rng: &mut Rng) -> VillagerEvents {
    let daylight = world.daylight();
    let night = daylight < 0.3;
    let mut ev = VillagerEvents::default();
    let player_pos = player.pos;
    let sheep_positions: Vec<Vec3> = mobs
        .iter()
        .filter(|m| m.kind == MobKind::Sheep && m.health > 0.0)
        .map(|m| m.pos)
        .collect();

    for v in villagers.iter_mut() {
        if v.health <= 0.0 {
            continue;
        }
        v.hurt_timer = (v.hurt_timer - dt).max(0.0);
        v.flee_timer = (v.flee_timer - dt).max(0.0);
        v.attack_cd = (v.attack_cd - dt).max(0.0);
        v.work_cd = (v.work_cd - dt).max(0.0);
        v.think_timer = (v.think_timer - dt).max(0.0);
        v.detour_timer = (v.detour_timer - dt).max(0.0);

        // children grow up into adults with a fresh starter tool
        if v.child {
            v.age += dt;
            if v.age >= CHILD_GROW_SECS {
                v.child = false;
                v.health = VILLAGER_MAX_HP;
                v.tool = Some(ItemStack::new(starter_tool_id(v.profession), 1));
                v.think_timer = 0.0;
            }
        }

        // offers restock 120 s after the first one runs out
        if v.any_exhausted() {
            if v.restock_timer <= 0.0 {
                v.restock_timer = RESTOCK_SECS;
            }
            v.restock_timer -= dt;
            if v.restock_timer <= 0.0 {
                for o in v.trades.iter_mut() {
                    o.restock();
                }
                v.restock_timer = 0.0;
                world.clear_trade_state_for(v.village, v.index);
            }
        } else {
            v.restock_timer = 0.0;
        }
        v.ambient_timer -= dt;
        if v.ambient_timer <= 0.0 {
            v.ambient_timer = 5.0 + rng.f32() * 8.0;
            if v.pos.distance(player_pos) < 16.0 {
                ev.ambient.push(v.pos + Vec3::new(0.0, 1.5, 0.0));
            }
        }

        // ---- hunger, eating and regeneration ----
        v.hunger = (v.hunger - HUNGER_DRAIN * dt).max(0.0);
        if v.hunger < EAT_THRESHOLD && v.work_cd <= 0.0 {
            let st = world.village_stock_mut(v.village);
            if st.food > 0 {
                st.food -= 1;
                v.hunger = (v.hunger + EAT_RESTORE).min(20.0);
                v.work_cd = 0.8;
            }
        }
        if v.hunger < 3.0 {
            v.health -= 0.5 * dt;
            v.hurt_timer = v.hurt_timer.max(0.1);
        } else if v.hunger >= 16.0 && v.health < VILLAGER_MAX_HP {
            v.health = (v.health + 0.6 * dt).min(VILLAGER_MAX_HP);
        }
        maintain_tool(world, v);

        // zombies within 12 blocks (when the player is not the closer target) chase and bite
        for m in mobs.iter_mut() {
            if !matches!(m.kind, MobKind::Zombie | MobKind::Raider) || m.health <= 0.0 {
                continue;
            }
            let d_v = m.pos.distance(v.pos);
            if d_v >= 12.0 {
                continue;
            }
            if m.pos.distance(player_pos) > 12.0 {
                let flat = Vec3::new(v.pos.x - m.pos.x, 0.0, v.pos.z - m.pos.z).normalize_or_zero();
                if flat.length_squared() > 0.5 {
                    m.wander_dir = flat;
                    m.wander_timer = 0.6;
                }
            }
            let flat = Vec3::new(m.pos.x - v.pos.x, 0.0, m.pos.z - v.pos.z).length();
            if flat < 1.3 && (m.pos.y - v.pos.y).abs() < 1.8 && m.attack_cooldown <= 0.0 {
                m.attack_cooldown = 1.0;
                v.hurt(2.0, m.pos);
                ev.hurt.push(v.pos + Vec3::new(0.0, 1.2, 0.0));
            }
        }
        if v.health <= 0.0 {
            continue;
        }

        // nearest hostile mob within 9 blocks (for fighting or fleeing)
        let mut threat: Option<(usize, f32)> = None;
        let mut best_threat = 9.0f32;
        for (i, m) in mobs.iter().enumerate() {
            if m.kind.hostile() && m.health > 0.0 && (m.pos.y - v.pos.y).abs() < 6.0 {
                let d = Vec3::new(m.pos.x - v.pos.x, 0.0, m.pos.z - v.pos.z).length();
                if d < best_threat {
                    best_threat = d;
                    threat = Some((i, d));
                }
            }
        }
        let brave = !v.child && matches!(v.profession, Profession::Smith | Profession::Trader | Profession::Shepherd);

        let mut wish = Vec3::ZERO;
        let mut speed = 1.6f32;
        if v.flee_timer > 0.0 {
            let away = Vec3::new(v.pos.x - v.flee_from.x, 0.0, v.pos.z - v.flee_from.z);
            wish = away.normalize_or_zero();
            speed = 3.0;
        } else if !brave && threat.is_some() && best_threat < 5.0 {
            let ti = threat.unwrap().0;
            let mp = mobs[ti].pos;
            wish = Vec3::new(v.pos.x - mp.x, 0.0, v.pos.z - mp.z).normalize_or_zero();
            speed = if v.child { 2.2 } else { 2.8 };
        } else if brave && threat.is_some() {
            let (ti, _) = threat.unwrap();
            let mp = mobs[ti].pos;
            let to = Vec3::new(mp.x - v.pos.x, 0.0, mp.z - v.pos.z);
            let d = to.length();
            if d > 1.3 {
                wish = to / d.max(0.001);
                speed = 2.4;
            }
            if d < 1.9 && (mp.y - v.pos.y).abs() < 2.2 && v.attack_cd <= 0.0 {
                let dmg = 2.0 + tool_tier(v) as f32;
                let inv = 1.0 / d.max(0.3);
                let m = &mut mobs[ti];
                m.health -= dmg;
                m.hurt_timer = 0.35;
                m.vel.x += to.x * inv * 3.0;
                m.vel.z += to.z * inv * 3.0;
                m.vel.y += 2.0;
                v.attack_cd = 1.0;
                use_tool(v);
            }
        } else if night {
            let to_home = Vec3::new(v.home.x - v.pos.x, 0.0, v.home.z - v.pos.z);
            let d = to_home.length();
            if d > 1.0 {
                wish = to_home / d;
                speed = 2.0;
            }
        } else if v.child {
            let from_center = Vec3::new(v.pos.x - v.center.x, 0.0, v.pos.z - v.center.z);
            speed = 1.1;
            if from_center.length() > 8.0 {
                wish = -from_center.normalize_or_zero();
            } else {
                v.wander_timer -= dt;
                if v.wander_timer <= 0.0 {
                    v.wander_timer = 2.0 + rng.f32() * 4.0;
                    if rng.f32() < 0.4 {
                        v.wander_dir = Vec3::ZERO;
                    } else {
                        let a = rng.f32() * TAU;
                        v.wander_dir = Vec3::new(a.cos(), 0.0, a.sin());
                    }
                }
                wish = v.wander_dir * 0.6;
            }
        } else {
            // adult daytime: autonomous work
            if v.work_cd <= 0.0 {
                if let Some((rx, ry, rz, crop)) = v.replant.take() {
                    if world.get_block(rx, ry, rz) == AIR {
                        world.set_block(rx, ry, rz, crop);
                    }
                }
            }
            if v.think_timer <= 0.0 {
                v.think_timer = 1.4 + rng.f32() * 0.9;
                if v.task == WorkTask::Idle {
                    choose_task(world, v, &sheep_positions);
                    if v.task != WorkTask::Idle {
                        if let Some(wp) = v.work_pos {
                            let radius = (task_reach(v.task) - 0.1).max(1.5);
                            v.path = find_path(world, v.pos, wp, radius);
                            v.path_idx = 0;
                        }
                    }
                }
            }
            // shepherds keep tracking the nearest nearby sheep
            if v.task == WorkTask::Tend {
                let mut best: Option<(Vec3, f32)> = None;
                for &p in &sheep_positions {
                    if dist_flat(p.x, p.z, v.center.x, v.center.z) > 22.0 {
                        continue;
                    }
                    let d = dist_flat(p.x, p.z, v.pos.x, v.pos.z);
                    if best.map_or(true, |(_, bd)| d < bd) {
                        best = Some((p, d));
                    }
                }
                if let Some((p, _)) = best {
                    v.work_pos = Some(p);
                } else {
                    finish_task(v);
                }
            }
            if v.task != WorkTask::Idle {
                if let Some(wp) = v.work_pos {
                    let to = Vec3::new(wp.x - v.pos.x, 0.0, wp.z - v.pos.z);
                    let d = to.length();
                    let reach = task_reach(v.task);
                    if d > reach {
                        // follow BFS waypoints when available; fall back to heading straight
                        let mut way = to / d.max(0.001);
                        while v.path_idx < v.path.len() {
                            let (px, pz) = v.path[v.path_idx];
                            let pd = dist_flat(px as f32 + 0.5, pz as f32 + 0.5, v.pos.x, v.pos.z);
                            if pd < 1.0 {
                                v.path_idx += 1;
                            } else {
                                let vx = px as f32 + 0.5 - v.pos.x;
                                let vz = pz as f32 + 0.5 - v.pos.z;
                                let l = (vx * vx + vz * vz).sqrt().max(0.001);
                                way = Vec3::new(vx / l, 0.0, vz / l);
                                break;
                            }
                        }
                        wish = way;
                        speed = match v.task {
                            WorkTask::Build | WorkTask::Chop | WorkTask::Quarry => 2.2,
                            _ => 2.0,
                        };
                    } else if v.work_cd <= 0.0 {
                        do_task(world, v);
                    }
                } else {
                    finish_task(v);
                }
            }
            if v.task == WorkTask::Idle && wish.length_squared() <= 0.01 {
                // traders convert gathered logs into planks while idle
                if v.profession == Profession::Trader && v.work_cd <= 0.0 {
                    let st = world.village_stock_mut(v.village);
                    if st.wood > 0 {
                        st.wood -= 1;
                        st.planks += 4;
                        v.work_cd = 1.0;
                    }
                }
                v.wander_timer -= dt;
                if v.wander_timer <= 0.0 {
                    v.wander_timer = 2.0 + rng.f32() * 4.5;
                    if rng.f32() < 0.3 {
                        v.wander_dir = Vec3::ZERO;
                    } else {
                        let a = rng.f32() * TAU;
                        v.wander_dir = Vec3::new(a.cos(), 0.0, a.sin());
                    }
                }
                wish = v.wander_dir;
                let from_center = Vec3::new(v.pos.x - v.center.x, 0.0, v.pos.z - v.center.z);
                if from_center.length() > 12.0 {
                    wish = -from_center.normalize_or_zero();
                    v.wander_dir = wish;
                }
            }
        }

        // when a worker is stuck against an obstacle, sidestep for a moment
        if v.detour_timer > 0.0 && wish.length_squared() > 0.01 {
            wish = v.detour_dir;
        }
        // never step out of loaded chunks when standing in generated terrain
        if wish.length_squared() > 0.01 {
            let cx = v.pos.x.floor() as i32;
            let cz = v.pos.z.floor() as i32;
            let nx = (v.pos.x + wish.x * 0.8).floor() as i32;
            let nz = (v.pos.z + wish.z * 0.8).floor() as i32;
            if world.is_loaded(cx, cz) && !world.is_loaded(nx, nz) {
                wish = Vec3::ZERO;
            }
        }
        // clamp the physics step so coarse test/UI ticks cannot tunnel villagers through terrain
        let mdt = dt.min(0.1);
        let target = wish * speed;
        let k = 1.0 - (-8.0 * mdt).exp();
        v.vel.x += (target.x - v.vel.x) * k;
        v.vel.z += (target.z - v.vel.z) * k;
        v.vel.y = (v.vel.y - 28.0 * mdt).max(-50.0);

        if wish.length_squared() > 0.01 {
            let target_yaw = wish.x.atan2(wish.z);
            let mut diff = target_yaw - v.yaw;
            while diff > PI {
                diff -= TAU;
            }
            while diff < -PI {
                diff += TAU;
            }
            v.yaw += diff * (1.0 - (-8.0 * dt).exp());
        }

        // push through leaves: break foliage cells around a moving villager
        if wish.length_squared() > 0.05 {
            let cx = v.pos.x.floor() as i32;
            let cz = v.pos.z.floor() as i32;
            let cy = v.pos.y.floor() as i32;
            for dz in -1..=1i32 {
                for dx in -1..=1i32 {
                    for dy in 0..=1i32 {
                        let (x, z, y) = (cx + dx, cz + dz, cy + dy);
                        if is_leaf_block(world.get_block(x, y, z)) {
                            world.set_block(x, y, z, AIR);
                        }
                    }
                }
            }
        }
        let mut og = v.on_ground;
        move_mob(world, &mut v.pos, &mut v.vel, VILLAGER_HALF_WIDTH, VILLAGER_HEIGHT, mdt, &mut og, true);
        v.on_ground = og;
        let hs = (v.vel.x * v.vel.x + v.vel.z * v.vel.z).sqrt();
        v.walking = hs > 0.2;
        if v.walking {
            v.walk_phase += mdt * (4.0 + hs * 2.2);
        }
        if v.on_ground && wish.length_squared() > 0.1 && hs < 0.3 {
            v.wander_timer = 0.0;
            let needs_detour = v.task != WorkTask::Idle || night || v.flee_timer > 0.0;
            if needs_detour && v.detour_timer <= 0.0 {
                let perp = Vec3::new(-wish.z, 0.0, wish.x);
                let side = if rng.f32() < 0.5 { 1.0 } else { -1.0 };
                v.detour_dir = perp * side;
                v.detour_timer = 0.8 + rng.f32() * 0.7;
                v.vel.y = 8.2;
                v.path.clear();
                v.path_idx = 0;
                v.think_timer = v.think_timer.min(0.2);
            } else if !night && v.flee_timer <= 0.0 && v.wander_dir.length_squared() > 0.0 && v.task == WorkTask::Idle {
                let a = v.yaw + PI * 0.5 + rng.f32() * PI;
                v.wander_dir = Vec3::new(a.sin(), 0.0, a.cos());
            }
        }
        if v.pos.y < -10.0 {
            v.health = 0.0;
        }
    }

    // ---- alchemists heal injured neighbours with brewed herbs ----
    let alchemists: Vec<(usize, (i32, i32), Vec3)> = villagers
        .iter()
        .enumerate()
        .filter(|(_, v)| v.health > 0.0 && !v.child && v.profession == Profession::Alchemist)
        .map(|(i, v)| (i, v.village, v.pos))
        .collect();
    for (ai, key, apos) in alchemists {
        if world.village_stock.get(&key).map_or(true, |s| s.herbs == 0) {
            continue;
        }
        let mut target: Option<usize> = None;
        let mut worst = VILLAGER_MAX_HP - 2.0;
        for (i, v) in villagers.iter().enumerate() {
            if i == ai || v.health <= 0.0 || v.village != key || v.health >= worst {
                continue;
            }
            if v.pos.distance(apos) > 10.0 {
                continue;
            }
            target = Some(i);
            worst = v.health;
        }
        if let Some(ti) = target {
            if let Some(st) = world.village_stock.get_mut(&key) {
                st.herbs -= 1;
            }
            let v = &mut villagers[ti];
            v.health = (v.health + 6.0).min(VILLAGER_MAX_HP);
            v.hurt_timer = v.hurt_timer.max(0.2);
        }
    }

    // ---- village-level management: housing plan + births ----
    let mut keys: Vec<(i32, i32)> = Vec::new();
    for v in villagers.iter() {
        if v.health > 0.0 && !keys.contains(&v.village) {
            keys.push(v.village);
        }
    }
    let mut births: Vec<Villager> = Vec::new();
    for key in keys {
        world.village_stock_mut(key);
        let cd = {
            let e = world.village_birth_cd.entry(key).or_insert(0.0);
            *e = (*e - dt).max(0.0);
            *e
        };
        let built = *world.village_built.get(&key).unwrap_or(&0);
        let Some((wx, wz, hv)) = world.village_site(key.0, key.1) else { continue };
        // plan a new cottage once the shared store can pay for it
        if built < MAX_BUILT_HOUSES && !world.village_blueprints.contains_key(&key) {
            let (planks, cobble) = world
                .village_stock
                .get(&key)
                .map(|s| (s.planks, s.cobble))
                .unwrap_or((0, 0));
            if planks >= 40 && cobble >= 20 {
                if let Some(plan) = make_house_plan(world, wx, wz, hv.wrapping_add(built.wrapping_mul(977)), built) {
                    let mut need_p = 0u32;
                    let mut need_c = 0u32;
                    for &(_, _, _, id) in &plan {
                        if id == OAK_PLANKS {
                            need_p += 1;
                        } else if id == COBBLE {
                            need_c += 1;
                        }
                    }
                    let paid = {
                        let st = world.village_stock_mut(key);
                        if st.planks >= need_p && st.cobble >= need_c {
                            st.planks -= need_p;
                            st.cobble -= need_c;
                            true
                        } else {
                            false
                        }
                    };
                    if paid {
                        world.village_blueprints.insert(key, plan);
                    }
                }
            }
        }
        // births need a spare built house, enough food and two adults
        let extra = *world.village_extra.get(&key).unwrap_or(&0);
        let adults = villagers.iter().filter(|v| v.village == key && v.health > 0.0 && !v.child).count();
        if cd <= 0.0 && extra < built && extra < MAX_EXTRA_VILLAGERS && adults >= 2 {
            let food_ok = world.village_stock.get(&key).map_or(false, |s| s.food >= BIRTH_FOOD);
            if food_ok {
                if let Some(st) = world.village_stock.get_mut(&key) {
                    st.food -= BIRTH_FOOD;
                }
                world.village_extra.insert(key, extra + 1);
                world.village_birth_cd.insert(key, BIRTH_COOLDOWN);
                let index = 5 + extra as u8;
                let prof = Profession::from_index((((hv >> 8) + index as u32) % 5) as u8).unwrap_or(Profession::Farmer);
                let ang = (hv % 628) as f32 * 0.01 + extra as f32 * 2.1;
                let bx = wx as f32 + 0.5 + ang.cos() * 3.0;
                let bz = wz as f32 + 0.5 + ang.sin() * 3.0;
                let gy = world.column_info(bx.floor() as i32, bz.floor() as i32).height as f32 + 1.02;
                let center = villagers
                    .iter()
                    .find(|v| v.village == key)
                    .map(|v| v.center)
                    .unwrap_or(Vec3::new(wx as f32 + 0.5, gy, wz as f32 + 0.5));
                births.push(Villager::new_child(key, index, prof, Vec3::new(bx, gy, bz), center, hv));
            }
        }
    }

    // dead villagers: report, free the house slot if an extra villager died
    let dead: Vec<Vec3> = villagers.iter().filter(|v| v.health <= 0.0).map(|v| v.pos).collect();
    for p in dead {
        ev.killed.push(p);
    }
    let dead_extra: Vec<(i32, i32)> = villagers
        .iter()
        .filter(|v| v.health <= 0.0 && v.index >= 5)
        .map(|v| v.village)
        .collect();
    for k in dead_extra {
        if let Some(e) = world.village_extra.get_mut(&k) {
            *e = e.saturating_sub(1);
        }
    }
    villagers.retain(|v| v.health > 0.0);
    villagers.extend(births);
    ev
}

/// Ray vs the villager's AABB; returns the hit distance.
pub fn ray_villager(v: &Villager, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<f32> {
    let hw = VILLAGER_HALF_WIDTH + 0.14;
    let h = VILLAGER_HEIGHT + 0.05;
    let min = Vec3::new(v.pos.x - hw, v.pos.y, v.pos.z - hw);
    let max = Vec3::new(v.pos.x + hw, v.pos.y + h, v.pos.z + hw);
    let mut tmin = 0.0f32;
    let mut tmax = max_dist;
    for i in 0..3 {
        let o = origin[i];
        let d = dir[i];
        if d.abs() < 1e-6 {
            if o < min[i] || o > max[i] {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (min[i] - o) * inv;
            let mut t2 = (max[i] - o) * inv;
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
    Some(tmin)
}

#[derive(Clone, Copy)]
struct VBox {
    cx: f32,
    cy: f32,
    cz: f32,
    sx: f32,
    sy: f32,
    sz: f32,
    tile: u8,
    front: Option<u8>,
    swing: u8,
    pivot_y: f32,
}

/// Box model: brown robe body, folded arms, dark legs, skin head with face on the front.
fn villager_boxes(prof: Profession) -> Vec<VBox> {
    let robe = match prof {
        Profession::Farmer => t::WOOL_WHITE + 3, // yellow
        Profession::Smith => t::WOOL_WHITE + 7,  // black
        Profession::Trader => t::WOOL_WHITE + 1, // red
        Profession::Shepherd => t::WOOL_WHITE,   // white
        Profession::Alchemist => t::WOOL_WHITE + 6, // purple
    };
    let b = |cx, cy, cz, sx, sy, sz, tile, front, swing, pivot_y| VBox { cx, cy, cz, sx, sy, sz, tile, front, swing, pivot_y };
    vec![
        b(-0.13, 0.34, 0.0, 0.2, 0.68, 0.22, t::LEG_DARK, None, 1, 0.68),
        b(0.13, 0.34, 0.0, 0.2, 0.68, 0.22, t::LEG_DARK, None, 2, 0.68),
        // robe body
        b(0.0, 0.95, 0.0, 0.54, 0.62, 0.32, robe, None, 0, 0.0),
        // crossed arms
        b(0.0, 1.02, 0.22, 0.5, 0.16, 0.16, robe, None, 0, 0.0),
        // head + big nose
        b(0.0, 1.5, 0.0, 0.48, 0.48, 0.48, t::PLAYER_SKIN, Some(t::PLAYER_FACE), 0, 0.0),
        b(0.0, 1.46, 0.3, 0.1, 0.16, 0.12, t::PLAYER_SKIN, None, 0, 0.0),
    ]
}

pub fn build_villager_mesh(villagers: &[Villager], verts: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    for v in villagers {
        let mut boxes = villager_boxes(v.profession);
        if let Some(st) = v.tool {
            boxes.push(VBox {
                cx: 0.36,
                cy: 0.95,
                cz: 0.22,
                sx: 0.13,
                sy: 0.62,
                sz: 0.13,
                tile: items::item_props(st.id).tile,
                front: None,
                swing: 1,
                pivot_y: 1.1,
            });
        }
        let scale = if v.child { 0.65 } else { 1.0 };
        let sin_y = v.yaw.sin();
        let cos_y = v.yaw.cos();
        let bright = if v.hurt_timer > 0.0 { 1.35 } else { 1.0 };
        for b in &boxes {
            let swing = if b.swing != 0 && v.walking {
                let ph = v.walk_phase + if b.swing == 1 { 0.0 } else { PI };
                ph.sin() * 0.5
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
                    let mut lx = b.cx + (c[0] as f32 - 0.5) * b.sx;
                    let mut ly = b.cy + (c[1] as f32 - 0.5) * b.sy;
                    let mut lz = b.cz + (c[2] as f32 - 0.5) * b.sz;
                    if swing != 0.0 {
                        let py = ly - b.pivot_y;
                        let pz = lz - b.cz;
                        ly = b.pivot_y + py * cs - pz * sn;
                        lz = b.cz + py * sn + pz * cs;
                    }
                    let wx = lx * cos_y + lz * sin_y;
                    let wz = -lx * sin_y + lz * cos_y;
                    verts.push(Vertex {
                        pos: [v.pos.x + wx * scale, v.pos.y + ly * scale, v.pos.z + wz * scale],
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::{INV_SIZE, ItemStack};
    use crate::mobs::Mob;
    use crate::world::World;

    fn find_village(_seed: u32) -> (World, i32, i32) {
        // village sites are sparse (biome + hash checks), scan a few seeds and region cells
        for seed in [42u32, 1, 7, 99, 123, 2024, 555, 31337] {
            let w = World::new(seed);
            for rz in -3..=3 {
                for rx in -3..=3 {
                    if w.village_site(rx, rz).is_some() {
                        return (w, rx, rz);
                    }
                }
            }
        }
        panic!("no village found in any scanned seed");
    }

    #[test]
    fn village_plan_is_deterministic_with_five_professions() {
        let (w, rx, rz) = find_village(42);
        let p1 = village_plan(&w, rx, rz).expect("plan");
        let p2 = village_plan(&w, rx, rz).expect("plan again");
        assert_eq!(p1.key, (rx, rz));
        assert_eq!(p1.villagers.len(), 5);
        let mut profs: Vec<u8> = p1.villagers.iter().map(|v| v.profession.index()).collect();
        profs.sort();
        assert_eq!(profs, vec![0, 1, 2, 3, 4], "every profession appears once");
        for (a, b) in p1.villagers.iter().zip(p2.villagers.iter()) {
            assert_eq!(a.profession, b.profession);
            assert_eq!(a.pos, b.pos);
            assert_eq!(a.trades, b.trades);
            assert_eq!(a.yaw, b.yaw);
            // near the village center (within its ~22 block footprint)
            let flat = Vec3::new(a.pos.x - p1.center.x, 0.0, a.pos.z - p1.center.z).length();
            assert!(flat < 22.0, "villager spawned {} blocks from the center", flat);
            assert!((a.pos.y - (w.column_info(a.pos.x.floor() as i32, a.pos.z.floor() as i32).height as f32 + 1.02)).abs() < 0.05);
            assert!(a.trades.len() == 3);
        }
        // a plan for a non-village region cell is None
        let empty = (-2..=2).flat_map(|z| (-2..=2).map(move |x| (x, z))).any(|(x, z)| {
            let p = village_plan(&w, x, z);
            p.is_none()
        });
        assert!(empty, "expected at least one non-village cell");
    }

    #[test]
    fn trade_pools_are_valid_and_deterministic() {
        for prof in Profession::ALL {
            let p = pool(prof);
            assert_eq!(p.len(), 6, "{:?} pool should have 6 offers", prof);
            for o in p {
                assert!(o.give_count > 0 && o.receive_count > 0);
                assert_ne!(items::item_props(o.give_id).name, "UNKNOWN", "bad give item {} for {:?}", o.give_id, prof);
                assert_ne!(items::item_props(o.receive_id).name, "UNKNOWN", "bad receive item {} for {:?}", o.receive_id, prof);
                assert!(o.give_id != o.receive_id);
            }
            for idx in 0..6u8 {
                let a = trades_for(prof, 0xABCDEF, idx);
                let b = trades_for(prof, 0xABCDEF, idx);
                assert_eq!(a, b, "trades_for must be deterministic");
                assert_eq!(a.len(), 3);
                for st in &a {
                    assert!(p.contains(&st.offer), "offer must come from the profession pool");
                    assert!((MIN_TRADES_PER_OFFER..=MAX_TRADES_PER_OFFER).contains(&st.max_uses), "uses out of range: {}", st.max_uses);
                    assert_eq!((st.uses, st.demand), (0, 0), "fresh offers start unused");
                }
                let mut uniq: Vec<TradeOffer> = a.iter().map(|s| s.offer).collect();
                uniq.sort_by_key(|o| (o.give_id, o.give_count, o.receive_id, o.receive_count));
                uniq.dedup();
                assert_eq!(uniq.len(), 3, "offers must be distinct");
            }
        }
    }

    #[test]
    fn try_trade_moves_exact_items_and_never_loses_anything() {
        let offer = TradeOffer { give_id: OAK_PLANKS as u16, give_count: 12, receive_id: FOOD_ITEM_BASE + 1, receive_count: 3 };
        // not enough -> untouched
        let mut inv = Inventory::new();
        inv.slots[0] = Some(ItemStack::new(OAK_PLANKS as u16, 11));
        assert!(try_trade(&mut inv, &offer).is_err());
        assert_eq!(inv.count(OAK_PLANKS as u16), 11);
        assert_eq!(inv.count(FOOD_ITEM_BASE + 1), 0);
        // exact payment across multiple slots
        inv.slots[1] = Some(ItemStack::new(OAK_PLANKS as u16, 5));
        let left = try_trade(&mut inv, &offer).expect("enough planks");
        assert!(left.is_none());
        assert_eq!(inv.count(OAK_PLANKS as u16), 4);
        assert_eq!(inv.count(FOOD_ITEM_BASE + 1), 3);
        // tool reward gets full durability
        let tool_offer = TradeOffer { give_id: ITEM_IRON_INGOT, give_count: 4, receive_id: TOOL_ITEM_BASE + 2 * 4 + 0, receive_count: 1 };
        inv.slots[2] = Some(ItemStack::new(ITEM_IRON_INGOT, 4));
        try_trade(&mut inv, &tool_offer).expect("enough ingots");
        let (_, tier) = items::tool_info(TOOL_ITEM_BASE + 2 * 4 + 0).expect("tool id");
        let tool = inv.slots.iter().flatten().find(|s| s.id == TOOL_ITEM_BASE + 2 * 4 + 0).expect("granted tool");
        assert_eq!(tool.dur, items::TIER_DURABILITY[tier as usize] as u16);
        // full inventory: payment succeeds, leftover is returned (nothing vanishes)
        let mut full = Inventory::new();
        for s in full.slots.iter_mut() {
            *s = Some(ItemStack::new(COBBLE as u16, 64));
        }
        // partial stack payment keeps the slot occupied, so the reward has nowhere to go
        full.slots[0] = Some(ItemStack::new(OAK_PLANKS as u16, 20));
        let leftover = try_trade(&mut full, &offer).expect("can pay");
        assert_eq!(leftover.map(|s| (s.id, s.count)), Some((FOOD_ITEM_BASE + 1, 3)));
        assert_eq!(full.count(OAK_PLANKS as u16), 8);
        assert_eq!(full.count(FOOD_ITEM_BASE + 1), 0);
    }

    #[test]
    fn inventory_remove_item_is_atomic() {
        let mut inv = Inventory::new();
        assert!(!inv.remove_item(OAK_PLANKS as u16, 1));
        inv.slots[3] = Some(ItemStack::new(OAK_PLANKS as u16, 10));
        assert!(!inv.remove_item(OAK_PLANKS as u16, 11));
        assert_eq!(inv.count(OAK_PLANKS as u16), 10);
        assert!(inv.remove_item(OAK_PLANKS as u16, 4));
        assert_eq!(inv.count(OAK_PLANKS as u16), 6);
        assert_eq!(INV_SIZE, 36);
    }

    #[test]
    fn villagers_wander_near_the_village() {
        let (mut w, rx, rz) = find_village(42);
        // make sure the village chunks are loaded so ground queries work
        if let Some((wx, wz, _)) = w.village_site(rx, rz) {
            let cx = wx.div_euclid(16);
            let cz = wz.div_euclid(16);
            for dz in -2..=2 {
                for dx in -2..=2 {
                    w.ensure_chunk(cx + dx, cz + dz);
                }
            }
        }
        let plan = village_plan(&w, rx, rz).unwrap();
        let center = plan.center;
        let mut villagers = plan.villagers;
        let player = Player::new(center + Vec3::new(6.0, 0.0, 0.0));
        let mut mobs: Vec<Mob> = Vec::new();
        let mut rng = Rng::new(7);
        let start_x: Vec<f32> = villagers.iter().map(|v| v.pos.x).collect();
        for _ in 0..600 {
            let _ = update_villagers(&mut w, &mut villagers, &mut mobs, &player, 1.0 / 30.0, &mut rng);
        }
        assert_eq!(villagers.len(), 5, "no villager should die in an empty village");
        let mut moved = 0;
        for (i, v) in villagers.iter().enumerate() {
            let flat = Vec3::new(v.pos.x - center.x, 0.0, v.pos.z - center.z).length();
            assert!(flat < 22.0, "villager {} wandered {} blocks away", i, flat);
            assert!(v.pos.y > center.y - 8.0, "villager {} fell to {}", i, v.pos.y);
            if (v.pos.x - start_x[i]).abs() > 0.4 || v.walking {
                moved += 1;
            }
            assert!(v.pos.is_finite());
        }
        assert!(moved > 0, "villagers should walk around");
    }

    #[test]
    fn villagers_go_home_at_night_and_flee_when_hurt() {
        let (mut w, rx, rz) = find_village(42);
        let plan = village_plan(&w, rx, rz).unwrap();
        let home = plan.villagers[0].home;
        let mut villagers = plan.villagers;
        let player = Player::new(home + Vec3::new(20.0, 0.0, 0.0));
        let mut mobs: Vec<Mob> = Vec::new();
        let mut rng = Rng::new(3);
        // night: daylight() must be low -> set the world time to midnight
        w.time = 12000.0;
        assert!(w.daylight() < 0.3, "test setup expects night");
        // put the villager 8 blocks from home
        villagers[0].pos = home + Vec3::new(8.0, 0.0, 0.0);
        for _ in 0..450 {
            let _ = update_villagers(&mut w, &mut villagers, &mut mobs, &player, 1.0 / 30.0, &mut rng);
        }
        let d = Vec3::new(villagers[0].pos.x - home.x, 0.0, villagers[0].pos.z - home.z).length();
        assert!(d < 3.0, "villager should walk home at night, still {} blocks away", d);

        // flee: hurt from the +X side pushes the villager to -X
        w.time = 0.0;
        let v = &mut villagers[1];
        v.pos = plan.center;
        v.vel = Vec3::ZERO;
        let before_x = v.pos.x;
        v.hurt(2.0, v.pos + Vec3::new(2.0, 0.0, 0.0));
        for _ in 0..45 {
            let _ = update_villagers(&mut w, &mut villagers, &mut mobs, &player, 1.0 / 30.0, &mut rng);
        }
        assert!(villagers[1].pos.x < before_x - 0.2, "hurt villager should flee away from the attacker");
    }

    #[test]
    fn zombie_bites_and_kills_villager() {
        let (mut w, rx, rz) = find_village(42);
        let plan = village_plan(&w, rx, rz).unwrap();
        let mut villagers = plan.villagers;
        let center = plan.center;
        // player far away so the zombie prefers the villager
        let player = Player::new(center + Vec3::new(40.0, 0.0, 40.0));
        let mut mobs = vec![Mob::new(MobKind::Zombie, villagers[0].pos + Vec3::new(0.6, 0.0, 0.0))];
        let mut rng = Rng::new(9);
        let hp0 = villagers[0].health;
        let ev = update_villagers(&mut w, &mut villagers, &mut mobs, &player, 1.0 / 30.0, &mut rng);
        assert!(villagers[0].health < hp0, "adjacent zombie should bite");
        assert!(!ev.hurt.is_empty(), "a hurt cue must be emitted");
        // kill it: lethal damage, zombie bites again after its cooldown
        villagers[0].health = 0.5;
        mobs[0].attack_cooldown = 0.0;
        let ev2 = update_villagers(&mut w, &mut villagers, &mut mobs, &player, 1.0 / 30.0, &mut rng);
        assert_eq!(villagers.len(), 4, "dead villager is removed");
        assert!(!ev2.killed.is_empty(), "death cue emitted");
    }

    #[test]
    fn burning_ticks_damage_and_expires() {
        let mut m = Mob::new(MobKind::Pig, Vec3::new(0.0, 70.0, 0.0));
        assert!(!m.tick_burn(0.1), "not burning -> no tick");
        m.burning = 1.0;
        m.burn_tick = 0.0;
        assert!(m.tick_burn(0.1), "first burn tick fires immediately");
        assert!(!m.tick_burn(0.1), "cooldown between burn ticks");
        let mut fired = 1;
        for _ in 0..25 {
            if m.tick_burn(0.1) {
                fired += 1;
            }
        }
        assert!(fired >= 2, "burning should keep ticking while it lasts, fired {}", fired);
        assert_eq!(m.burning, 0.0, "burning expires");
        for _ in 0..20 {
            assert!(!m.tick_burn(0.1), "no burn ticks after expiry");
        }
        let mut v = Villager::new((0, 0), 0, Profession::Farmer, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, 1);
        v.burning = 4.0;
        assert!(v.tick_burn(0.1));
        assert!(!v.tick_burn(0.1));
        assert!(v.hurt_timer > 0.0, "burning flashes the hurt shimmer");
    }

    #[test]
    fn offer_limits_demand_discount_and_restock() {
        // OfferState arithmetic
        let base = TradeOffer { give_id: OAK_PLANKS as u16, give_count: 12, receive_id: FOOD_ITEM_BASE + 1, receive_count: 3 };
        let mut st = OfferState { offer: base, uses: 0, max_uses: 4, demand: 0 };
        assert_eq!(st.effective_offer(0).give_count, 12);
        assert_eq!(st.effective_offer(REP_DISCOUNT).give_count, 11, "reputation discount -1");
        assert_eq!(st.effective_offer(REP_DISCOUNT + 4).give_count, 11, "below honored stays -1");
        assert_eq!(st.effective_offer(REP_HONORED).give_count, 10, "honored discount -2");
        assert_eq!(st.effective_offer(REP_DISCOUNT + 30).give_count, 10);
        assert_eq!(reputation_tier(REP_REFUSE), "HOSTILE");
        assert_eq!(reputation_tier(0), "NEUTRAL");
        assert_eq!(reputation_tier(12), "FRIENDLY");
        assert_eq!(reputation_tier(REP_DISCOUNT), "TRUSTED");
        assert_eq!(reputation_tier(REP_HONORED), "HONORED");
        st.record_trade();
        assert_eq!((st.uses, st.demand), (1, 0));
        st.record_trade();
        assert_eq!((st.uses, st.demand), (2, 1), "demand grows every 2 trades");
        st.record_trade();
        st.record_trade();
        assert_eq!(st.demand, 2);
        for _ in 0..10 {
            st.record_trade();
        }
        assert!(st.exhausted());
        assert_eq!(st.uses_left(), 0);
        assert_eq!(st.demand, MAX_DEMAND, "demand capped at 4");
        assert_eq!(st.effective_offer(0).give_count, 12 + MAX_DEMAND, "price increases up to +4");
        st.restock();
        assert_eq!((st.uses, st.demand), (0, 0));
        assert_eq!(st.effective_offer(0).give_count, 12, "restock resets price");
        // discount never drops below 1 given
        let cheap = OfferState { offer: TradeOffer { give_count: 1, ..base }, uses: 0, max_uses: 4, demand: 0 };
        assert_eq!(cheap.effective_offer(REP_DISCOUNT).give_count, 1);

        // villager trade rules: refusal, out of stock, payment
        let mut v = Villager::new((0, 0), 0, Profession::Farmer, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, 123);
        let mut inv = Inventory::new();
        let first_give = v.trades[0].offer.give_id;
        for k in 0..9 {
            inv.slots[k] = Some(ItemStack::new(first_give, 64));
        }
        let eff = v.trades[0].effective_offer(0);
        assert_eq!(v.try_trade(0, REP_REFUSE, &mut inv).err(), Some(TradeError::Refuses));
        assert_eq!(v.try_trade(9, 0, &mut inv).err(), Some(TradeError::NoOffer));
        let max = v.trades[0].max_uses;
        for i in 0..max {
            v.try_trade(0, 0, &mut inv).unwrap_or_else(|e| panic!("trade {} failed: {:?}", i, e));
        }
        assert!(v.trades[0].exhausted());
        assert_eq!(v.try_trade(0, 0, &mut inv).err(), Some(TradeError::OutOfStock));
        assert!(!inv.is_empty());
        let _ = eff;

        // restock timer: arms at 120 s when exhausted, resets uses/demand and saved state
        let (mut w, rx, rz) = find_village(42);
        if let Some((wx, wz, _)) = w.village_site(rx, rz) {
            let (cx, cz) = (wx.div_euclid(16), wz.div_euclid(16));
            for dz in -2..=2 {
                for dx in -2..=2 {
                    w.ensure_chunk(cx + dx, cz + dz);
                }
            }
        }
        let plan = village_plan(&w, rx, rz).unwrap();
        let key = plan.key;
        let mut villagers = plan.villagers;
        // exhaust villager 0's first offer and persist it
        villagers[0].trades[0].uses = villagers[0].trades[0].max_uses;
        villagers[0].trades[0].demand = 2;
        w.set_trade_state(key, villagers[0].index, 0, villagers[0].trades[0].uses, 2);
        let player = Player::new(plan.center + Vec3::new(6.0, 0.0, 0.0));
        let mut mobs: Vec<Mob> = Vec::new();
        let mut rng = Rng::new(7);
        let _ = update_villagers(&mut w, &mut villagers, &mut mobs, &player, 0.5, &mut rng);
        assert!((villagers[0].restock_timer - (RESTOCK_SECS - 0.5)).abs() < 0.2, "restock timer armed at 120 s");
        for _ in 0..240 {
            let _ = update_villagers(&mut w, &mut villagers, &mut mobs, &player, 0.5, &mut rng);
        }
        assert_eq!((villagers[0].trades[0].uses, villagers[0].trades[0].demand), (0, 0), "restocked after 120 s");
        assert_eq!(w.trade_state(key, villagers[0].index, 0), (0, 0), "persisted state cleared on restock");
        assert_eq!(villagers[0].restock_timer, 0.0);
    }

    #[test]
    fn ray_villager_hits_and_misses() {
        let (w, rx, rz) = find_village(42);
        let plan = village_plan(&w, rx, rz).unwrap();
        let v = &plan.villagers[0];
        let eye = v.pos + Vec3::new(0.0, 1.5, 0.0) + Vec3::new(0.0, 0.0, -4.0);
        let hit = ray_villager(v, eye, Vec3::new(0.0, 0.0, 1.0), 6.0);
        assert!(hit.is_some() && hit.unwrap() > 2.0 && hit.unwrap() < 4.0);
        assert!(ray_villager(v, eye, Vec3::new(0.0, 0.0, -1.0), 6.0).is_none());
        assert!(ray_villager(v, eye, Vec3::new(0.0, 0.0, 1.0), 1.0).is_none());
    }

    #[test]
    fn villager_mesh_is_valid_for_all_professions() {
        let (w, rx, rz) = find_village(42);
        let plan = village_plan(&w, rx, rz).unwrap();
        let mut verts = Vec::new();
        let mut indices = Vec::new();
        build_villager_mesh(&plan.villagers, &mut verts, &mut indices);
        assert!(!verts.is_empty() && !indices.is_empty());
        assert_eq!(indices.len() % 6, 0);
        assert!(verts.iter().all(|v| v.pos.iter().all(|c| c.is_finite())));
        assert!(indices.iter().all(|&i| (i as usize) < verts.len()));
        // all four professions have their own robe tile somewhere in the mesh
        for prof in Profession::ALL {
            let mut vs = Vec::new();
            let mut is = Vec::new();
            let one = vec![plan.villagers.iter().find(|v| v.profession == prof).unwrap().clone()];
            build_villager_mesh(&one, &mut vs, &mut is);
            assert!(!vs.is_empty());
            let robe = villager_boxes(prof)[2].tile;
            let expected_uv = tile_uv(robe, SIDE_UV[0][0], SIDE_UV[0][1]);
            assert!(vs.iter().any(|v| v.uv == expected_uv));
        }
        let _ = VILLAGE_HOUSES.len();
    }

    fn sim_world() -> (World, (i32, i32), Vec<Villager>, Player) {
        let (mut w, rx, rz) = find_village(42);
        if let Some((wx, wz, _)) = w.village_site(rx, rz) {
            let (cx, cz) = (wx.div_euclid(16), wz.div_euclid(16));
            for dz in -3..=3 {
                for dx in -3..=3 {
                    w.ensure_chunk(cx + dx, cz + dz);
                }
            }
        }
        let plan = village_plan(&w, rx, rz).unwrap();
        let player = Player::new(plan.center + Vec3::new(40.0, 0.0, 40.0));
        (w, plan.key, plan.villagers, player)
    }

    fn ground_at(w: &World, x: i32, z: i32) -> f32 {
        w.column_info(x, z).height as f32 + 1.02
    }

    #[test]
    fn villagers_eat_repair_tools_regenerate_and_fight() {
        let (mut w, key, mut villagers, player) = sim_world();
        let center = villagers[0].center;
        let mut v = villagers.remove(0);
        v.profession = Profession::Farmer;
        v.pos = center;
        v.vel = Vec3::ZERO;
        v.home = center;
        // eat from the shared store when hungry
        {
            let st = w.village_stock_mut(key);
            st.food = 2;
            st.planks = 5;
        }
        v.hunger = 10.0;
        v.work_cd = 0.0;
        v.tool = Some(ItemStack::new(starter_tool_id(Profession::Farmer), 1));
        v.tool.as_mut().unwrap().dur = 1;
        let mut mobs: Vec<Mob> = Vec::new();
        let mut rng = Rng::new(11);
        let mut list = vec![v];
        for _ in 0..40 {
            let _ = update_villagers(&mut w, &mut list, &mut mobs, &player, 0.05, &mut rng);
        }
        let st = w.village_stock.get(&key).unwrap();
        assert!(st.food < 2, "hungry villager should eat from the village store (food {})", st.food);
        assert!(list[0].hunger > 12.0, "eating restores hunger (hunger {})", list[0].hunger);
        let max_dur = items::TIER_DURABILITY[0] as u16;
        assert_eq!(list[0].tool.map(|t| t.dur), Some(max_dur), "low tool should be repaired from stock");
        assert!(st.planks < 5, "repair consumes one plank");

        // regeneration when well fed
        list[0].health = 8.0;
        list[0].hunger = 19.0;
        for _ in 0..40 {
            let _ = update_villagers(&mut w, &mut list, &mut mobs, &player, 0.05, &mut rng);
        }
        assert!(list[0].health > 8.4, "well-fed villager regenerates (hp {})", list[0].health);

        // brave Smith fights a zombie at night
        let (mut w, key, mut villagers, player) = sim_world();
        let center = villagers[0].center;
        w.time = 0.75 * crate::world::DAY_LENGTH;
        let mut smith = villagers.remove(1);
        smith.profession = Profession::Smith;
        let gy = ground_at(&w, center.x.floor() as i32 + 2, center.z.floor() as i32);
        smith.pos = Vec3::new(center.x + 2.0, gy, center.z);
        smith.home = center;
        smith.vel = Vec3::ZERO;
        let mut mobs = vec![Mob::new(MobKind::Zombie, smith.pos + Vec3::new(1.5, 0.0, 0.0))];
        mobs[0].attack_cooldown = 1.0;
        let mut list = vec![smith];
        for _ in 0..60 {
            let _ = update_villagers(&mut w, &mut list, &mut mobs, &player, 0.05, &mut rng);
        }
        assert!(mobs[0].health < 20.0, "brave Smith should hit the zombie (hp {})", mobs[0].health);
        let _ = key;
    }

    #[test]
    fn villagers_perform_profession_tasks() {
        // --- Farmer harvests a crop and replants it ---
        let (mut w, key, villagers, player) = sim_world();
        let center = villagers[0].center;
        let mut farmer = villagers.into_iter().find(|v| v.profession == Profession::Farmer).unwrap();
        let crop = find_crop(&w, center, farmer.pos).expect("village farm has crops");
        farmer.pos = Vec3::new(crop.0 as f32 + 2.5, ground_at(&w, crop.0 + 2, crop.2), crop.2 as f32 + 0.5);
        farmer.vel = Vec3::ZERO;
        w.village_stock_mut(key).food = 8;
        let mut mobs: Vec<Mob> = Vec::new();
        let mut rng = Rng::new(5);
        let mut list = vec![farmer];
        for _ in 0..200 {
            let _ = update_villagers(&mut w, &mut list, &mut mobs, &player, 0.05, &mut rng);
        }
        assert!(w.village_stock[&key].food > 8, "Farmer should add harvested food (food {})", w.village_stock[&key].food);
        // after the replant timer the crop is back on the farm plot
        let replanted = (0..40).any(|_| {
            let _ = update_villagers(&mut w, &mut list, &mut mobs, &player, 0.05, &mut rng);
            matches!(w.get_block(crop.0, crop.1, crop.2), DANDELION | DRY_GRASS)
        });
        assert!(replanted, "Farmer should replant the harvested crop");

        // --- Trader chops a tree for wood ---
        let (mut w, key, villagers, player) = sim_world();
        let center = villagers[0].center;
        let mut trader = villagers.into_iter().find(|v| v.profession == Profession::Trader).unwrap();
        let ccx = center.x.floor() as i32;
        let ccz = center.z.floor() as i32;
        let mut tree = None;
        let off = ((ccx as u32).wrapping_mul(31) ^ ccz as u32) % 1000;
        'find: for &rad in &[10.0f32, 14.0, 18.0] {
            for k in 0..24u32 {
                let ang = off as f32 * 0.006 + k as f32 * TAU / 24.0;
                let x = ccx + (ang.cos() * rad).round() as i32;
                let z = ccz + (ang.sin() * rad).round() as i32;
                if !w.is_loaded(x, z) {
                    continue;
                }
                let c = w.column_info(x, z);
                if c.height <= crate::world::SEA_LEVEL + 2 {
                    continue;
                }
                let top = w.get_block(x, c.height, z);
                if !is_solid(top) || is_liquid(top) || matches!(top, GRAVEL | FARMLAND) {
                    continue;
                }
                let clear = (1..=5).all(|dy| {
                    let b = w.get_block(x, c.height + dy, z);
                    b == AIR || is_plant(b)
                });
                if clear {
                    tree = Some((x, c.height, z));
                    break 'find;
                }
            }
        }
        let (tx, ty, tz) = tree.expect("free ground for a test tree");
        for dy in 1..=3 {
            w.set_block(tx, ty + dy, tz, OAK_LOG);
        }
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            w.set_block(tx + dx, ty + 3, tz + dz, OAK_LEAVES);
        }
        trader.pos = Vec3::new(tx as f32 + 2.5, ground_at(&w, tx + 2, tz), tz as f32 + 0.5);
        trader.vel = Vec3::ZERO;
        let (p0, wd0) = {
            let st = w.village_stock_mut(key);
            (st.planks, st.wood)
        };
        let mut list = vec![trader];
        for _ in 0..160 {
            let _ = update_villagers(&mut w, &mut list, &mut mobs, &player, 0.05, &mut rng);
        }
        assert_eq!(w.get_block(tx, ty + 3, tz), AIR, "Trader should chop the tree log");
        let st = w.village_stock[&key];
        assert!(
            st.wood + st.planks > wd0 + p0,
            "chopping + conversion should add wood/planks (wood {} planks {} before {}/{})",
            st.wood,
            st.planks,
            wd0,
            p0
        );

        // --- Smith smelts ore and mines stone/ore ---
        let (mut w, key, villagers, player) = sim_world();
        let center = villagers[0].center;
        let mut smith = villagers.into_iter().find(|v| v.profession == Profession::Smith).unwrap();
        smith.pos = center;
        smith.vel = Vec3::ZERO;
        {
            let st = w.village_stock_mut(key);
            st.iron_ore = 1;
            st.coal = 1;
            st.iron = 0;
        }
        let mut list = vec![smith];
        for _ in 0..80 {
            let _ = update_villagers(&mut w, &mut list, &mut mobs, &player, 0.05, &mut rng);
        }
        let st = w.village_stock[&key];
        assert_eq!((st.iron, st.iron_ore, st.coal), (1, 0, 0), "Smith should smelt iron ore with coal");
        // quarry a placed coal ore block via an explicit task
        let (mut w, key, villagers, player) = sim_world();
        let center = villagers[0].center;
        let mut smith = villagers.into_iter().find(|v| v.profession == Profession::Smith).unwrap();
        let ccx = center.x.floor() as i32;
        let ccz = center.z.floor() as i32;
        let (qx, qz) = (ccx + 4, ccz + 4);
        let qy = w.column_info(qx, qz).height - 1;
        w.set_block(qx, qy, qz, COAL_ORE);
        {
            let st = w.village_stock_mut(key);
            st.coal = 0;
            st.iron_ore = 0;
        }
        smith.pos = Vec3::new(qx as f32 + 1.0, ground_at(&w, qx, qz), qz as f32 + 0.5);
        smith.think_timer = 999.0;
        smith.work_cd = 0.0;
        smith.task = WorkTask::Quarry;
        smith.work_block = Some((qx, qy, qz));
        smith.work_pos = Some(Vec3::new(qx as f32 + 0.5, qy as f32, qz as f32 + 0.5));
        let mut list = vec![smith];
        for _ in 0..20 {
            let _ = update_villagers(&mut w, &mut list, &mut mobs, &player, 0.05, &mut rng);
        }
        assert_eq!(w.get_block(qx, qy, qz), AIR, "Smith should quarry the ore block");
        assert_eq!(w.village_stock[&key].coal, 1, "quarried coal ore adds coal to the store");

        // --- Shepherd collects wool from a sheep ---
        let (mut w, key, villagers, player) = sim_world();
        let center = villagers[0].center;
        let mut shepherd = villagers.into_iter().find(|v| v.profession == Profession::Shepherd).unwrap();
        let sx = center.x.floor() as i32 + 3;
        let sz = center.z.floor() as i32;
        let sy = ground_at(&w, sx, sz);
        shepherd.pos = Vec3::new(sx as f32 + 0.5, sy, sz as f32 + 0.5);
        shepherd.vel = Vec3::ZERO;
        let mut mobs = vec![Mob::new(MobKind::Sheep, Vec3::new(sx as f32 + 1.5, sy, sz as f32 + 1.0))];
        let mut list = vec![shepherd];
        for _ in 0..120 {
            let _ = update_villagers(&mut w, &mut list, &mut mobs, &player, 0.05, &mut rng);
        }
        assert!(w.village_stock[&key].wool >= 1, "Shepherd should collect wool (wool {})", w.village_stock[&key].wool);

        // --- Alchemist gathers herbs and heals an injured neighbour ---
        let (mut w, key, villagers, player) = sim_world();
        let center = villagers[0].center;
        let mut alch = villagers.iter().find(|v| v.profession == Profession::Alchemist).unwrap().clone();
        let mut patient = villagers.iter().find(|v| v.profession == Profession::Farmer).unwrap().clone();
        let ccx = center.x.floor() as i32;
        let ccz = center.z.floor() as i32;
        let off = ((ccx as u32).wrapping_mul(13) ^ ccz as u32) % 1000;
        let mut herb = None;
        'herb: for &rad in &[6.0f32, 10.0, 14.0] {
            for k in 0..16u32 {
                let ang = off as f32 * 0.007 + k as f32 * TAU / 16.0;
                let x = ccx + (ang.cos() * rad).round() as i32;
                let z = ccz + (ang.sin() * rad).round() as i32;
                if !w.is_loaded(x, z) {
                    continue;
                }
                let h = w.column_info(x, z).height;
                let top = w.get_block(x, h, z);
                if !is_solid(top) || is_liquid(top) || matches!(top, GRAVEL | FARMLAND) {
                    continue;
                }
                if (1..=4).all(|dy| {
                    let b = w.get_block(x, h + dy, z);
                    b == AIR || is_plant(b)
                }) {
                    herb = Some((x, h, z));
                    break 'herb;
                }
            }
        }
        let (ax, ah, az) = herb.expect("free ground for a test herb");
        w.set_block(ax, ah + 1, az, GLOW_MUSHROOM);
        let ay = ground_at(&w, ax, az);
        alch.pos = Vec3::new(ax as f32 + 1.5, ay, az as f32 + 0.5);
        alch.vel = Vec3::ZERO;
        w.village_stock_mut(key).herbs = 0;
        let mut list = vec![alch, patient];
        for _ in 0..80 {
            let _ = update_villagers(&mut w, &mut list, &mut mobs, &player, 0.05, &mut rng);
        }
        assert!(w.village_stock[&key].herbs >= 1, "Alchemist should gather the mushroom (herbs {})", w.village_stock[&key].herbs);
        // injured villager standing next to the alchemist gets healed using a herb
        let hpos = list[0].pos;
        list[1].pos = hpos + Vec3::new(1.0, 0.0, 0.0);
        list[1].health = 8.0;
        w.village_stock_mut(key).herbs = 1;
        let _ = update_villagers(&mut w, &mut list, &mut mobs, &player, 0.05, &mut rng);
        assert!(list[1].health > 8.5, "Alchemist heals an injured villager (hp {})", list[1].health);
        assert_eq!(w.village_stock[&key].herbs, 0, "healing consumes one herb");
    }

    #[test]
    fn villagers_build_houses_have_children_and_grow_them() {
        let (mut w, key, mut villagers, player) = sim_world();
        {
            let st = w.village_stock_mut(key);
            st.planks = 220;
            st.cobble = 110;
            st.food = 60;
        }
        let edits_before: usize = w.edits.values().map(|m| m.len()).sum();
        let mut mobs: Vec<Mob> = Vec::new();
        let mut rng = Rng::new(13);
        for _ in 0..1700 {
            let _ = update_villagers(&mut w, &mut villagers, &mut mobs, &player, 0.05, &mut rng);
        }
        let built = *w.village_built.get(&key).unwrap_or(&0);
        let edits_after: usize = w.edits.values().map(|m| m.len()).sum();
        assert!(built >= 1, "villagers should finish at least one house (built {})", built);
        assert!(edits_after > edits_before + 50, "house blocks should be placed in the world ({} -> {})", edits_before, edits_after);
        let extra = *w.village_extra.get(&key).unwrap_or(&0);
        assert!(extra >= 1, "a built house and food should lead to a birth (extra {})", extra);
        assert!(villagers.len() >= 6, "the village should have an extra villager (len {})", villagers.len());
        let child = villagers.iter().find(|v| v.child).expect("a child should be born");
        assert_eq!(child.health > 0.0, true);
        // child grows into an adult with a starter tool
        let mut child = child.clone();
        child.age = CHILD_GROW_SECS - 0.01;
        let mut list = vec![child];
        let _ = update_villagers(&mut w, &mut list, &mut mobs, &player, 0.05, &mut rng);
        assert!(!list[0].child, "child should grow up after CHILD_GROW_SECS");
        assert!(list[0].tool.is_some(), "grown child gets a starter tool");
    }

    #[test]
    fn village_simulation_state_survives_save_roundtrip() {
        use crate::player::{Player, PlayerSave};
        let (mut w, key, _villagers, _p) = sim_world();
        {
            let st = w.village_stock_mut(key);
            st.wood = 7;
            st.planks = 123;
            st.cobble = 45;
            st.coal = 6;
            st.iron_ore = 4;
            st.iron = 3;
            st.food = 21;
            st.wool = 9;
            st.herbs = 2;
        }
        w.village_extra.insert(key, 2);
        w.village_built.insert(key, 1);
        let plan = vec![(1i32, 70i32, 2i32, OAK_PLANKS), (3, 71, 4, COBBLE)];
        w.village_blueprints.insert(key, plan.clone());
        let p = Player::new(w.spawn);
        let ps = PlayerSave::from_player(&p);
        let path = std::env::temp_dir().join(format!("mcr_village_sim_{}.mcr", std::process::id()));
        let path = path.to_str().unwrap().to_string();
        w.save_with_nether(&path, &ps, &[], None).expect("save");
        let (back, _p, _m, _o) = World::load_full(&path).expect("load");
        let _ = std::fs::remove_file(&path);
        assert_eq!(back.village_stock.get(&key), w.village_stock.get(&key));
        assert_eq!(back.village_extra.get(&key), Some(&2));
        assert_eq!(back.village_built.get(&key), Some(&1));
        assert_eq!(back.village_blueprints.get(&key), Some(&plan));
        // extra born villagers are reconstructed by village_plan
        let plan2 = village_plan(&back, key.0, key.1).expect("replan");
        assert_eq!(plan2.villagers.len(), 7, "5 base + 2 born villagers");
    }

}
