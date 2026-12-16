// Villagers: village NPCs with professions, barter trades, daily AI, rays and a box mesh.

use std::f32::consts::{PI, TAU};

use glam::Vec3;

use crate::atlas::t;
use crate::block::*;
use crate::items::{
    self, Inventory, ItemStack, FOOD_ITEM_BASE, ITEM_BONE, ITEM_COAL, ITEM_DIAMOND, ITEM_GOLD_INGOT,
    ITEM_IRON_INGOT, ITEM_REDSTONE_DUST, ITEM_STRING, ITEM_STICK, ITEM_QUARTZ, TOOL_ITEM_BASE,
};
use crate::mesh::{tile_uv, Vertex, CORNERS, FACE_SHADE, FLAT_UV, SIDE_UV};
use crate::mobs::{move_mob, Mob, MobKind};
use crate::noise::Rng;
use crate::player::Player;
use crate::world::{World, VILLAGE_HOUSES};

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
pub const REP_REFUSE: i32 = -20;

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

const FARMER_POOL: [TradeOffer; 5] = [
    off(OAK_PLANKS as u16, 12, FOOD_ITEM_BASE + 1, 3),
    off(COBBLE as u16, 8, FOOD_ITEM_BASE + 3, 2),
    off(ITEM_STICK, 16, FOOD_ITEM_BASE + 5, 4),
    off(OAK_LOG as u16, 8, FOOD_ITEM_BASE + 1, 4),
    off(ITEM_QUARTZ, 2, FOOD_ITEM_BASE + 1, 4),
];

const SMITH_POOL: [TradeOffer; 5] = [
    off(ITEM_COAL, 6, ITEM_IRON_INGOT, 1),
    off(ITEM_IRON_INGOT, 4, TOOL_ITEM_BASE + 2 * 4 + 0, 1), // iron pickaxe
    off(ITEM_IRON_INGOT, 3, TOOL_ITEM_BASE + 2 * 4 + 3, 1), // iron sword
    off(ITEM_GOLD_INGOT, 4, ITEM_DIAMOND, 1),
    off(ITEM_REDSTONE_DUST, 12, ITEM_DIAMOND, 1),
];

const TRADER_POOL: [TradeOffer; 5] = [
    off(ITEM_STRING, 8, ITEM_IRON_INGOT, 1),
    off(ITEM_BONE, 6, ITEM_GOLD_INGOT, 1),
    off(COBBLE as u16, 24, GLASS as u16, 4),
    off(ITEM_GOLD_INGOT, 1, GLASS as u16, 8),
    off(GLOWSTONE as u16, 2, ITEM_GOLD_INGOT, 2),
];

const SHEPHERD_POOL: [TradeOffer; 5] = [
    off(ITEM_STRING, 6, WOOL_WHITE as u16, 2),
    off(WOOL_WHITE as u16, 4, FOOD_ITEM_BASE + 5, 2),
    off(OAK_PLANKS as u16, 8, WOOL_WHITE as u16, 3),
    off(WOOL_WHITE as u16, 6, ITEM_STICK, 4),
    off(ITEM_REDSTONE_DUST, 6, (WOOL_WHITE + 1) as u16, 4), // red wool
];

const ALCHEMIST_POOL: [TradeOffer; 5] = [
    off(ITEM_QUARTZ, 2, ITEM_REDSTONE_DUST, 4),
    off(GLASS as u16, 8, GLOWSTONE as u16, 2),
    off(ITEM_GOLD_INGOT, 2, ITEM_QUARTZ, 6),
    off(OBSIDIAN as u16, 2, ITEM_QUARTZ, 4),
    off(ITEM_REDSTONE_DUST, 8, GLASS as u16, 4),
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
        if reputation >= REP_DISCOUNT {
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

/// Deterministic 3-of-5 offer set for a villager with 4..=8 uses per offer.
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
}

pub const VILLAGER_MAX_HP: f32 = 20.0;
pub const VILLAGER_HALF_WIDTH: f32 = 0.3;
pub const VILLAGER_HEIGHT: f32 = 1.86;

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
    Some(VillagePlan { key: (rx, rz), center, villagers })
}

#[derive(Default, Clone, Debug)]
pub struct VillagerEvents {
    pub hurt: Vec<Vec3>,
    pub killed: Vec<Vec3>,
    pub ambient: Vec<Vec3>,
}

/// Advance all villagers: wander around the village by day, head home at night, flee from
/// attackers, get bitten by zombies. Dead villagers are removed and reported in `killed`.
pub fn update_villagers(world: &mut World, villagers: &mut Vec<Villager>, mobs: &mut [Mob], player: &Player, dt: f32, rng: &mut Rng) -> VillagerEvents {
    let daylight = world.daylight();
    let night = daylight < 0.3;
    let mut ev = VillagerEvents::default();
    let player_pos = player.pos;
    for v in villagers.iter_mut() {
        if v.health <= 0.0 {
            continue;
        }
        v.hurt_timer = (v.hurt_timer - dt).max(0.0);
        v.flee_timer = (v.flee_timer - dt).max(0.0);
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
        // zombies within 12 blocks (when the player is not the closer target) chase and bite
        for m in mobs.iter_mut() {
            if m.kind != MobKind::Zombie || m.health <= 0.0 {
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

        let mut wish = Vec3::ZERO;
        let mut speed = 1.6f32;
        if v.flee_timer > 0.0 {
            let away = Vec3::new(v.pos.x - v.flee_from.x, 0.0, v.pos.z - v.flee_from.z);
            wish = away.normalize_or_zero();
            speed = 3.0;
        } else if night {
            let to_home = Vec3::new(v.home.x - v.pos.x, 0.0, v.home.z - v.pos.z);
            let d = to_home.length();
            if d > 1.0 {
                wish = to_home / d;
                speed = 2.0;
            }
        } else {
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

        let target = wish * speed;
        let k = 1.0 - (-8.0 * dt).exp();
        v.vel.x += (target.x - v.vel.x) * k;
        v.vel.z += (target.z - v.vel.z) * k;
        v.vel.y = (v.vel.y - 28.0 * dt).max(-50.0);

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

        let mut og = v.on_ground;
        move_mob(world, &mut v.pos, &mut v.vel, VILLAGER_HALF_WIDTH, VILLAGER_HEIGHT, dt, &mut og, true);
        v.on_ground = og;
        let hs = (v.vel.x * v.vel.x + v.vel.z * v.vel.z).sqrt();
        v.walking = hs > 0.2;
        if v.walking {
            v.walk_phase += dt * (4.0 + hs * 2.2);
        }
        if v.on_ground && wish.length_squared() > 0.1 && hs < 0.3 {
            v.wander_timer = 0.0;
            if !night && v.flee_timer <= 0.0 && v.wander_dir.length_squared() > 0.0 {
                let a = v.yaw + PI * 0.5 + rng.f32() * PI;
                v.wander_dir = Vec3::new(a.sin(), 0.0, a.cos());
            }
        }
        if v.pos.y < -10.0 {
            v.health = 0.0;
        }
    }
    let dead: Vec<Vec3> = villagers.iter().filter(|v| v.health <= 0.0).map(|v| v.pos).collect();
    for p in dead {
        ev.killed.push(p);
    }
    villagers.retain(|v| v.health > 0.0);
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
        let boxes = villager_boxes(v.profession);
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
                        pos: [v.pos.x + wx, v.pos.y + ly, v.pos.z + wz],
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
            assert_eq!(p.len(), 5, "{:?} pool should have 5 offers", prof);
            for o in p {
                assert!(o.give_count > 0 && o.receive_count > 0);
                assert_ne!(items::item_props(o.give_id).name, "UNKNOWN", "bad give item {} for {:?}", o.give_id, prof);
                assert_ne!(items::item_props(o.receive_id).name, "UNKNOWN", "bad receive item {} for {:?}", o.receive_id, prof);
                assert!(o.give_id != o.receive_id);
            }
            for idx in 0..5u8 {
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
        assert_eq!(st.effective_offer(REP_DISCOUNT + 30).give_count, 11);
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
        for k in 0..9 {
            inv.slots[k] = Some(ItemStack::new(OAK_PLANKS as u16, 64));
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
}
