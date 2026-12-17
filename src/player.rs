// Player state, first-person movement/collision, health and persistence.

use glam::Vec3;

use crate::block::{self, is_liquid, is_solid};
use crate::items::{Inventory, ItemStack};
use crate::world::{Cursor, World};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GameMode {
    Survival,
    Creative,
}

impl GameMode {
    pub fn index(self) -> u8 {
        match self {
            GameMode::Survival => 0,
            GameMode::Creative => 1,
        }
    }
    pub fn from_index(v: u8) -> GameMode {
        if v == 1 { GameMode::Creative } else { GameMode::Survival }
    }
}

pub const PLAYER_HALF_WIDTH: f32 = 0.3;
pub const PLAYER_HEIGHT: f32 = 1.8;
pub const EYE_HEIGHT: f32 = 1.62;
pub const GRAVITY: f32 = 28.0;
pub const JUMP_SPEED: f32 = 8.6;
/// Exhaustion needed to lose one hunger point (sprint ~7 s, walk ~60 s).
pub const HUNGER_EXHAUSTION: f32 = 4.0;
const EPS: f32 = 0.001;

#[derive(Default, Clone, Copy)]
pub struct Input {
    pub forward: bool,
    pub back: bool,
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub jump_pressed: bool,
    pub sneak: bool,
    pub sprint: bool,
    pub descend: bool,
}

pub const SKILL_MIGHT: usize = 0;
pub const SKILL_TOUGHNESS: usize = 1;
pub const SKILL_RECOVERY: usize = 2;
pub const SKILL_EFFICIENCY: usize = 3;
pub const SKILL_FORTUNE: usize = 4;
pub const SKILL_SWIFTNESS: usize = 5;
pub const SKILL_COUNT: usize = 6;
pub const SKILL_MAX: u8 = 5;
pub const SKILL_NAMES: [&str; SKILL_COUNT] = ["MIGHT", "TOUGHNESS", "RECOVERY", "EFFICIENCY", "FORTUNE", "SWIFTNESS"];
pub const SKILL_DESCS: [&str; SKILL_COUNT] = [
    "+1.0 melee damage per level",
    "-4% damage taken per level",
    "+0.12 HP/s passive healing per level",
    "+8% mining speed per level",
    "+8% double ore/crop drop chance per level",
    "+3% movement speed per level",
];

pub struct Player {
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub flying: bool,
    pub in_water: bool,
    pub head_in_water: bool,
    pub health: f32,
    pub max_health: f32,
    /// spellcasting mana (0..MANA_MAX), regenerates over time
    pub mana: f32,
    pub mode: GameMode,
    /// slots 0..9 are the hotbar, 9..36 the backpack
    pub inv: Inventory,
    /// portable 9-slot backpack opened by right-clicking a carried Backpack
    pub backpack: [Option<ItemStack>; 9],
    /// active potion effect timers: regen, speed, strength, night vision, fire resistance
    pub effects: [f32; 5],
    pub selected: usize,
    pub hunger: f32,
    pub exhaustion: f32,
    pub starve_timer: f32,
    pub spawn: Vec3,
    pub fall_distance: f32,
    pub damage_flash: f32,
    pub regen_timer: f32,
    pub walk_phase: f32,
    pub view_bob: f32,
    /// character level, xp toward the next level, unspent skill points and perk levels
    pub level: u32,
    pub xp: f32,
    pub skill_points: u32,
    pub skills: [u8; SKILL_COUNT],
}

impl Player {
    pub fn new(spawn: Vec3) -> Self {
        Self {
            pos: spawn,
            vel: Vec3::ZERO,
            yaw: 0.0,
            pitch: -0.1,
            on_ground: false,
            flying: false,
            in_water: false,
            head_in_water: false,
            health: 20.0,
            max_health: 20.0,
            mana: 100.0,
            mode: GameMode::Survival,
            inv: Inventory::new(),
            backpack: [None; 9],
            effects: [0.0; 5],
            selected: 0,
            hunger: 20.0,
            exhaustion: 0.0,
            starve_timer: 0.0,
            spawn,
            fall_distance: 0.0,
            damage_flash: 0.0,
            regen_timer: 0.0,
            walk_phase: 0.0,
            view_bob: 0.0,
            level: 0,
            xp: 0.0,
            skill_points: 0,
            skills: [0; SKILL_COUNT],
        }
    }

    /// XP required to advance from `level` to `level + 1`.
    pub fn xp_needed(level: u32) -> f32 {
        24.0 + level as f32 * 16.0
    }

    /// Add xp, spending it on levels and skill points. Returns the number of levels gained.
    pub fn add_xp(&mut self, amount: f32) -> u32 {
        if amount <= 0.0 || self.level >= 99 {
            return 0;
        }
        self.xp += amount;
        let mut gained = 0;
        while self.level < 99 && self.xp >= Self::xp_needed(self.level) {
            self.xp -= Self::xp_needed(self.level);
            self.level += 1;
            self.skill_points += 1;
            gained += 1;
        }
        gained
    }

    pub fn skill(&self, k: usize) -> u8 {
        self.skills.get(k).copied().unwrap_or(0)
    }

    /// Mining speed multiplier from the Efficiency skill.
    pub fn mining_mult(&self) -> f32 {
        1.0 + 0.08 * self.skill(SKILL_EFFICIENCY) as f32
    }

    /// Extra double-drop chance from the Fortune skill.
    pub fn fortune_bonus(&self) -> f32 {
        0.08 * self.skill(SKILL_FORTUNE) as f32
    }

    pub fn eye(&self) -> Vec3 {
        self.pos + Vec3::new(0.0, EYE_HEIGHT, 0.0)
    }

    pub fn forward(&self) -> Vec3 {
        let cp = self.pitch.cos();
        Vec3::new(-self.yaw.sin() * cp, self.pitch.sin(), -self.yaw.cos() * cp)
    }

    pub fn right(&self) -> Vec3 {
        Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin())
    }

    pub fn look(&mut self, dx: f32, dy: f32, sensitivity: f32) {
        self.yaw -= dx * sensitivity;
        self.pitch = (self.pitch - dy * sensitivity).clamp(-1.553, 1.553);
        if self.yaw > std::f32::consts::TAU {
            self.yaw -= std::f32::consts::TAU;
        } else if self.yaw < 0.0 {
            self.yaw += std::f32::consts::TAU;
        }
    }

    pub fn held(&self) -> Option<ItemStack> {
        self.inv.slots[self.selected.min(8)]
    }

    pub fn set_held(&mut self, stack: Option<ItemStack>) {
        let i = self.selected.min(8);
        self.inv.slots[i] = stack;
    }

    pub fn damage(&mut self, amount: f32) {
        if amount <= 0.0 || self.mode == GameMode::Creative {
            return;
        }
        // armor mitigation: 4% per armor point, capped at 80%; every hit wears the pieces
        let mut points: u32 = 0;
        let mut prot: u32 = 0;
        for (k, slot) in self.inv.armor.iter().enumerate() {
            if let Some(st) = slot {
                if let Some((ak, tier)) = crate::items::armor_info(st.id) {
                    if ak as usize == k {
                        points += crate::items::armor_points(tier, ak) as u32;
                        prot += crate::items::ench_level(st, crate::items::ENCH_PROTECTION) as u32;
                    }
                }
            }
        }
        let reduction = ((points as f32) * 0.04).min(0.8);
        let mut amount = amount * (1.0 - reduction);
        if prot > 0 {
            amount *= 1.0 - ((prot as f32) * 0.06).min(0.5);
        }
        if self.has_effect(crate::items::EFFECT_FIRE_RES) {
            amount *= 0.5;
        }
        if self.inv.has_accessory(crate::items::ITEM_AMULET_WARD) {
            amount *= 0.88;
        }
        amount *= 1.0 - 0.04 * self.skill(SKILL_TOUGHNESS) as f32;
        // a carried shield soaks half the damage and wears out instead
        if let Some(si) = self.inv.shield_slot() {
            let tower = self.inv.slots[si].map_or(false, |s| s.id == crate::items::ITEM_TOWER_SHIELD);
            amount *= if tower { 0.25 } else { 0.5 };
            let mut broke = false;
            if let Some(st) = self.inv.slots[si].as_mut() {
                if crate::items::wears_down(st) {
                    st.dur = st.dur.saturating_sub(1);
                }
                broke = st.dur == 0;
            }
            if broke {
                self.inv.slots[si] = None;
            }
        }
        for slot in self.inv.armor.iter_mut() {
            if let Some(st) = slot {
                if st.dur > 0 {
                    if crate::items::wears_down(st) {
                        st.dur = st.dur.saturating_sub(1);
                    }
                    if st.dur == 0 {
                        *slot = None;
                    }
                }
            }
        }
        self.health = (self.health - amount).max(0.0);
        self.damage_flash = 0.5;
        self.regen_timer = 0.0;
    }

    pub fn add_effect(&mut self, effect: usize, secs: f32) {
        if effect < self.effects.len() {
            self.effects[effect] = self.effects[effect].max(secs);
        }
    }

    pub fn has_effect(&self, effect: usize) -> bool {
        effect < self.effects.len() && self.effects[effect] > 0.0
    }

    /// Extra melee damage from the Strength potion and the Ring of Strength.
    pub fn strength_bonus(&self) -> f32 {
        let mut b = if self.has_effect(crate::items::EFFECT_STRENGTH) { 3.0 } else { 0.0 };
        if self.inv.has_accessory(crate::items::ITEM_RING_STRENGTH) {
            b += 1.5;
        }
        b += self.skill(SKILL_MIGHT) as f32;
        b
    }

    /// Extra melee damage from socketed rune stones (fire/frost +2, storm +3).
    pub fn rune_damage_bonus(&self) -> f32 {
        let mut b = 0.0;
        if self.inv.has_rune(crate::items::ITEM_RUNE_FIRE) { b += 2.0; }
        if self.inv.has_rune(crate::items::ITEM_RUNE_FROST) { b += 2.0; }
        if self.inv.has_rune(crate::items::ITEM_RUNE_STORM) { b += 3.0; }
        b
    }

    pub fn night_vision(&self) -> bool {
        self.has_effect(crate::items::EFFECT_NIGHT_VISION)
    }

    pub fn fire_resistant(&self) -> bool {
        self.has_effect(crate::items::EFFECT_FIRE_RES)
    }

    pub fn respawn(&mut self) {
        self.pos = self.spawn;
        self.vel = Vec3::ZERO;
        self.health = self.max_health;
        self.mana = 100.0;
        self.flying = false;
        self.fall_distance = 0.0;
        self.damage_flash = 0.0;
        self.starve_timer = 0.0;
        self.effects = [0.0; 5];
    }

    pub fn update(&mut self, dt: f32, world: &World, input: Input) {
        if self.mode == GameMode::Survival {
            self.flying = false;
        }
        if self.health <= 0.0 {
            // dead: the caller drops the inventory and respawns
            return;
        }
        // substep so large dt never tunnels through blocks
        let steps = if dt > 0.034 { 2 } else { 1 };
        let sub = dt / steps as f32;
        for _ in 0..steps {
            self.step(sub, world, input);
        }
        self.damage_flash = (self.damage_flash - dt).max(0.0);
        // potion effects tick down; regeneration heals while active
        for e in self.effects.iter_mut() {
            *e = (*e - dt).max(0.0);
        }
        if self.effects[crate::items::EFFECT_REGEN] > 0.0 && self.health > 0.0 && self.health < self.max_health {
            self.health = (self.health + 1.0 * dt).min(self.max_health);
        }
        // Amulet of Regeneration: slow passive healing at all times
        if self.inv.has_accessory(crate::items::ITEM_AMULET_REGEN) && self.health > 0.0 && self.health < self.max_health {
            self.health = (self.health + 0.35 * dt).min(self.max_health);
        }
        // Recovery skill: passive healing per level
        let rec = self.skill(SKILL_RECOVERY) as f32;
        if rec > 0.0 && self.health > 0.0 && self.health < self.max_health {
            self.health = (self.health + 0.12 * rec * dt).min(self.max_health);
        }
        if self.health < self.max_health && self.health > 0.0 {
            let can_regen = self.mode == GameMode::Creative || self.hunger >= 16.0;
            if can_regen {
                self.regen_timer += dt;
                let period = if self.mode == GameMode::Creative { 1.0 } else { 2.5 };
                if self.regen_timer > period {
                    self.regen_timer = 0.0;
                    self.health = (self.health + 1.0).min(self.max_health);
                }
            } else {
                self.regen_timer = 0.0;
            }
        } else {
            self.regen_timer = 0.0;
        }
        // starvation when the hunger bar is empty
        if self.mode == GameMode::Survival && self.hunger <= 0.0 {
            self.starve_timer += dt;
            if self.starve_timer >= 3.0 {
                self.starve_timer = 0.0;
                if self.health > 1.0 {
                    self.damage(1.0);
                }
            }
        } else {
            self.starve_timer = 0.0;
        }
        // smooth head-bob amount
        let target_bob = if self.on_ground && !self.flying {
            (self.vel.x * self.vel.x + self.vel.z * self.vel.z).sqrt() / 4.5
        } else {
            0.0
        };
        self.view_bob += (target_bob.min(1.3) - self.view_bob) * (dt * 10.0).min(1.0);
    }

    fn step(&mut self, dt: f32, world: &World, input: Input) {
        let eye = self.eye();
        self.head_in_water = is_liquid(world.get_block(eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32));
        self.in_water = self.head_in_water
            || is_liquid(world.get_block(self.pos.x.floor() as i32, (self.pos.y + 0.4).floor() as i32, self.pos.z.floor() as i32));

        if self.health <= 0.0 {
            return;
        }

        // desired horizontal movement
        let mut wish = Vec3::ZERO;
        let f = self.forward();
        let fh = Vec3::new(f.x, 0.0, f.z).normalize_or_zero();
        let rh = self.right();
        if input.forward { wish += fh; }
        if input.back { wish -= fh; }
        if input.right { wish += rh; }
        if input.left { wish -= rh; }
        let moving = wish.length_squared() > 0.0001;
        if moving {
            wish = wish.normalize();
        }
        let mut speed = if self.flying { 11.0 } else if input.sneak && !self.flying { 1.5 } else if input.sprint && input.forward { 5.8 } else { 4.3 };
        if self.in_water && !self.flying {
            speed *= 0.55;
        }
        if self.effects[crate::items::EFFECT_SPEED] > 0.0 {
            speed *= 1.4;
        }
        if self.inv.has_accessory(crate::items::ITEM_RING_HASTE) {
            speed *= 1.15;
        }
        if self.inv.has_accessory(crate::items::ITEM_BELT_TRAVELER) {
            speed *= 1.10;
        }
        if self.in_water && !self.flying && self.inv.has_accessory(crate::items::ITEM_AMULET_TIDE) {
            speed *= 1.25;
        }
        // Swiftness enchantment on the held weapon/tool: +3% speed per level
        let swift = self.held().map_or(0, |s| crate::items::ench_level(&s, crate::items::ENCH_SWIFT));
        if swift > 0 {
            speed *= 1.0 + 0.03 * swift as f32;
        }
        // Swiftness skill: +3% movement speed per level
        speed *= 1.0 + 0.03 * self.skill(SKILL_SWIFTNESS) as f32;
        if self.flying && input.sprint {
            speed *= 2.0;
        }
        let target = wish * speed;

        // horizontal velocity
        let control = if self.flying {
            8.0
        } else if self.in_water {
            5.0
        } else if self.on_ground {
            14.0
        } else {
            3.2
        };
        let k = 1.0 - (-control * dt).exp();
        self.vel.x += (target.x - self.vel.x) * k;
        self.vel.z += (target.z - self.vel.z) * k;

        // climbing a rope ladder: jump climbs up, otherwise a slow slide down
        let on_ladder = {
            let bx = self.pos.x.floor() as i32;
            let bz = self.pos.z.floor() as i32;
            let by = self.pos.y.floor() as i32;
            world.get_block(bx, by, bz) == block::ROPE_LADDER || world.get_block(bx, by + 1, bz) == block::ROPE_LADDER
        };

        // vertical
        if self.flying {
            let vy = (if input.jump { 1.0 } else { 0.0 } - if input.descend || input.sneak { 1.0 } else { 0.0 }) * speed * 0.9;
            let kk = 1.0 - (-10.0 * dt).exp();
            self.vel.y += (vy - self.vel.y) * kk;
            self.on_ground = false;
        } else if self.in_water {
            if input.jump {
                if self.head_in_water {
                    // swim up toward the surface (Amulet of the Tide swims up faster)
                    let up = if self.inv.has_accessory(crate::items::ITEM_AMULET_TIDE) { 5.4 } else { 4.4 };
                    self.vel.y += (up - self.vel.y) * (1.0 - (-9.0 * dt).exp());
                } else {
                    // head above the surface with the body still in water: a strong leap so a
                    // one-block shoreline ledge can be climbed
                    self.vel.y = 11.5;
                }
            } else {
                self.vel.y -= 8.0 * dt;
                if self.vel.y < -3.2 {
                    self.vel.y = -3.2;
                }
            }
            self.fall_distance = 0.0;
        } else if on_ladder {
            let target = if input.jump { 3.8 } else if input.sneak { 0.0 } else if moving { -1.4 } else { -0.9 };
            self.vel.y += (target - self.vel.y) * (1.0 - (-10.0 * dt).exp());
            self.fall_distance = 0.0;
        } else {
            if input.jump_pressed && self.on_ground {
                self.vel.y = JUMP_SPEED;
                self.on_ground = false;
                if self.mode == GameMode::Survival {
                    self.exhaustion += 0.05;
                }
            }
            self.vel.y = (self.vel.y - GRAVITY * dt).max(-55.0);
        }

        let edge_guard = input.sneak && self.on_ground && !self.flying && !self.in_water;
        let collided_ground = self.move_and_collide(world, dt, edge_guard);

        // fall damage
        if !self.flying && !self.in_water {
            if self.on_ground {
                if self.fall_distance > 3.6 {
                    let feather = if self.inv.has_accessory(crate::items::ITEM_BELT_FEATHER) { 0.5 } else { 1.0 };
                    let dmg = (self.fall_distance - 3.0) * 0.9 * feather;
                    self.damage(dmg.min(18.0));
                }
                self.fall_distance = 0.0;
            } else if self.vel.y < 0.0 {
                self.fall_distance += -self.vel.y * dt;
            }
        } else {
            self.fall_distance = 0.0;
        }
        if self.on_ground && !collided_ground && self.vel.y <= 0.0 {
            // walked off an edge
            self.on_ground = false;
        }

        // walking animation phase
        if self.on_ground && moving {
            self.walk_phase += dt * speed * 1.9;
        }
        // hunger drains with activity in survival: exhaustion per metre (sprint 0.10, walk 0.012)
        if self.mode == GameMode::Survival && self.on_ground && moving {
            let mut per_meter = if input.sprint && input.forward { 0.10 } else { 0.012 };
            if self.inv.has_accessory(crate::items::ITEM_BELT_STAMINA) {
                per_meter *= 0.65;
            }
            self.exhaustion += per_meter * speed * dt;
        }
        if self.mode == GameMode::Survival && self.exhaustion >= HUNGER_EXHAUSTION {
            self.exhaustion -= HUNGER_EXHAUSTION;
            self.hunger = (self.hunger - 1.0).max(0.0);
        }

        // safety: fell out of the world
        if self.pos.y < -20.0 {
            self.respawn();
        }
    }

    /// Moves the player with axis-separated AABB collision. Returns whether standing on ground.
    fn move_and_collide(&mut self, world: &World, dt: f32, edge_guard: bool) -> bool {
        let dx = self.vel.x * dt;
        let dz = self.vel.z * dt;
        let dy = self.vel.y * dt;
        let hw = PLAYER_HALF_WIDTH;
        let h = PLAYER_HEIGHT;

        // X
        if dx != 0.0 {
            let dir = if dx > 0.0 { 1 } else { -1 };
            if edge_guard && !has_ground_support(world, self.pos.x + dx, self.pos.y, self.pos.z, hw) {
                // sneaking: refuse to step off a ledge
                self.vel.x = 0.0;
            } else {
                self.pos.x += dx;
                if let Some(hit) = collide_axis(world, self.pos, hw, h, 0, dir) {
                    self.pos.x = if dir > 0 { hit - hw - EPS } else { hit + hw + EPS };
                    self.vel.x = 0.0;
                }
            }
        }
        // Z
        if dz != 0.0 {
            let dir = if dz > 0.0 { 1 } else { -1 };
            if edge_guard && !has_ground_support(world, self.pos.x, self.pos.y, self.pos.z + dz, hw) {
                self.vel.z = 0.0;
            } else {
                self.pos.z += dz;
                if let Some(hit) = collide_axis(world, self.pos, hw, h, 2, dir) {
                    self.pos.z = if dir > 0 { hit - hw - EPS } else { hit + hw + EPS };
                    self.vel.z = 0.0;
                }
            }
        }
        // Y
        let mut grounded = false;
        if dy != 0.0 {
            let dir = if dy > 0.0 { 1 } else { -1 };
            self.pos.y += dy;
            if let Some(hit) = collide_axis(world, self.pos, hw, h, 1, dir) {
                if dir > 0 {
                    self.pos.y = hit - h - EPS;
                } else {
                    self.pos.y = hit + EPS;
                    grounded = true;
                }
                self.vel.y = 0.0;
            }
        }
        // grounded check when resting (dy == 0)
        if !grounded && self.vel.y <= 0.0 {
            let probe = self.pos - Vec3::new(0.0, 0.02, 0.0);
            if collide_axis(world, probe, hw, h, 1, -1).is_some() {
                grounded = true;
            }
        }
        self.on_ground = grounded;
        grounded
    }
}

/// True if there is a solid block directly below the player's feet centre (Minecraft-style
/// sneak protection: the hitbox may overhang the ledge, but the centre never leaves the block).
fn has_ground_support(world: &World, x: f32, y: f32, z: f32, _hw: f32) -> bool {
    is_solid(world.get_block(x.floor() as i32, (y - 0.08).floor() as i32, z.floor() as i32))
}

/// Returns the boundary coordinate along `axis` when moving in direction `dir`
/// hits the first solid block, if the AABB overlaps one.
fn collide_axis(world: &World, pos: Vec3, hw: f32, h: f32, axis: usize, dir: i32) -> Option<f32> {
    let min = Vec3::new(pos.x - hw + EPS, pos.y + EPS, pos.z - hw + EPS);
    let max = Vec3::new(pos.x + hw - EPS, pos.y + h - EPS, pos.z + hw - EPS);
    let x0 = min.x.floor() as i32;
    let x1 = max.x.floor() as i32;
    let y0 = min.y.floor() as i32;
    let y1 = max.y.floor() as i32;
    let z0 = min.z.floor() as i32;
    let z1 = max.z.floor() as i32;
    for by in y0..=y1 {
        for bz in z0..=z1 {
            for bx in x0..=x1 {
                let id = world.get_block(bx, by, bz);
                if !is_solid(id) {
                    continue;
                }
                let boundary = match axis {
                    0 => if dir > 0 { bx as f32 } else { bx as f32 + 1.0 },
                    1 => if dir > 0 { by as f32 } else { by as f32 + 1.0 },
                    _ => if dir > 0 { bz as f32 } else { bz as f32 + 1.0 },
                };
                return Some(boundary);
            }
        }
    }
    None
}

pub struct PlayerSave {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub flying: bool,
    pub selected: u8,
    pub spawn: Vec3,
    pub mode: GameMode,
    pub hunger: f32,
    pub inv: Inventory,
    pub backpack: [Option<ItemStack>; 9],
    pub level: u32,
    pub xp: f32,
    pub skill_points: u32,
    pub skills: [u8; SKILL_COUNT],
}

impl PlayerSave {
    pub fn from_player(p: &Player) -> Self {
        Self {
            pos: p.pos,
            yaw: p.yaw,
            pitch: p.pitch,
            health: p.health,
            flying: p.flying,
            selected: p.selected as u8,
            spawn: p.spawn,
            mode: p.mode,
            hunger: p.hunger,
            inv: p.inv.clone(),
            backpack: p.backpack,
            level: p.level,
            xp: p.xp,
            skill_points: p.skill_points,
            skills: p.skills,
        }
    }
    pub fn apply(self, p: &mut Player) {
        p.pos = self.pos;
        p.yaw = self.yaw;
        p.pitch = self.pitch;
        p.health = self.health.clamp(1.0, p.max_health);
        p.flying = self.flying && self.mode == GameMode::Creative;
        p.selected = (self.selected as usize).min(8);
        p.spawn = self.spawn;
        p.mode = self.mode;
        p.hunger = self.hunger.clamp(0.0, 20.0);
        p.inv = self.inv;
        p.backpack = self.backpack;
        p.level = self.level;
        p.xp = self.xp;
        p.skill_points = self.skill_points;
        p.skills = self.skills;
        p.vel = Vec3::ZERO;
    }
    /// New-format (MCR3) player block: common fields, selected, mode, hunger and the 36-slot inventory.
    pub fn write(&self, out: &mut Vec<u8>) {
        for v in [self.pos.x, self.pos.y, self.pos.z, self.yaw, self.pitch, self.health, self.spawn.x, self.spawn.y, self.spawn.z] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.push(self.flying as u8);
        out.push(self.selected);
        out.push(self.mode.index());
        out.extend_from_slice(&self.hunger.to_le_bytes());
        self.inv.write(out);
    }
    /// `version` is the save format version (1/2 = old player block without inventory).
    pub fn read(r: &mut Cursor, version: u32) -> Option<Self> {
        let pos = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
        let yaw = r.f32()?;
        let pitch = r.f32()?;
        let health = r.f32()?;
        let spawn = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
        let flying = r.u8()? != 0;
        let (selected, mode, hunger, inv) = if version >= 3 {
            let selected = r.u8()?;
            let mode = GameMode::from_index(r.u8()?);
            let hunger = r.f32()?;
            let inv = Inventory::read(r, version)?;
            (selected, mode, hunger, inv)
        } else {
            // legacy hotbar: 9 block ids (ignored; old saves start with an empty survival inventory)
            for _ in 0..9 {
                r.u8()?;
            }
            let selected = r.u8()?;
            (selected, GameMode::Survival, 20.0f32, Inventory::new())
        };
        Some(Self {
            pos, yaw, pitch, health, flying, selected, spawn, mode, hunger, inv,
            backpack: [None; 9], level: 0, xp: 0.0, skill_points: 0, skills: [0; SKILL_COUNT],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::STONE;
    use crate::world::World;

    fn ledge_world() -> (World, i32) {
        let mut w = World::new(42);
        w.ensure_chunk(0, 0);
        let py = 112;
        for y in py..=(py + 8) {
            for z in 0..8 {
                for x in 0..8 {
                    w.set_block(x, y, z, block::AIR);
                }
            }
        }
        // 3 x 6 platform: x in 0..3, z in 0..6, walking surface at y = py + 1
        for z in 0..6 {
            for x in 0..3 {
                w.set_block(x, py, z, STONE);
            }
        }
        (w, py)
    }

    fn walk_input(sneak: bool) -> Input {
        Input { forward: true, sneak, ..Default::default() }
    }

    fn flat_arena() -> (World, i32) {
        let mut w = World::new(42);
        w.ensure_chunk(0, 0);
        let py = 112;
        for y in py..=(py + 8) {
            for z in 0..16 {
                for x in 0..16 {
                    w.set_block(x, y, z, block::AIR);
                }
            }
        }
        for z in 0..16 {
            for x in 0..16 {
                w.set_block(x, py, z, STONE);
            }
        }
        (w, py)
    }

    #[test]
    fn creative_ignores_damage_and_survival_takes_it() {
        let (w, py) = flat_arena();
        let mut p = Player::new(Vec3::new(8.5, py as f32 + 1.002, 8.5));
        p.damage(5.0);
        assert!((p.health - 15.0).abs() < 1e-5, "survival damage: {}", p.health);
        p.mode = GameMode::Creative;
        p.health = 20.0;
        p.damage(10.0);
        assert!((p.health - 20.0).abs() < 1e-5, "creative must ignore damage: {}", p.health);
        // falling in creative is harmless too
        let mut c = Player::new(Vec3::new(8.5, py as f32 + 30.0, 8.5));
        c.mode = GameMode::Creative;
        for _ in 0..240 {
            c.update(1.0 / 60.0, &w, Input::default());
        }
        assert!((c.health - 20.0).abs() < 1e-5);
    }

    #[test]
    fn starvation_damages_and_low_hunger_blocks_regen() {
        let (w, py) = flat_arena();
        // starving: 0 hunger -> loses health, but never below 1
        let mut p = Player::new(Vec3::new(8.5, py as f32 + 1.002, 8.5));
        p.hunger = 0.0;
        for _ in 0..300 {
            p.update(1.0 / 60.0, &w, Input::default());
        }
        assert!(p.health < 20.0 && p.health >= 1.0, "starvation should hurt: {}", p.health);
        // low hunger blocks regeneration
        let mut q = Player::new(Vec3::new(8.5, py as f32 + 1.002, 8.5));
        q.health = 10.0;
        q.hunger = 8.0;
        for _ in 0..300 {
            q.update(1.0 / 60.0, &w, Input::default());
        }
        assert!((q.health - 10.0).abs() < 1e-5, "regen with low hunger: {}", q.health);
        // well fed: regeneration works
        let mut r = Player::new(Vec3::new(8.5, py as f32 + 1.002, 8.5));
        r.health = 10.0;
        r.hunger = 20.0;
        for _ in 0..300 {
            r.update(1.0 / 60.0, &w, Input::default());
        }
        assert!(r.health > 10.0, "well-fed player should regenerate: {}", r.health);
    }

    #[test]
    fn sprinting_drains_hunger_through_exhaustion() {
        let (w, py) = flat_arena();
        let mut p = Player::new(Vec3::new(1.5, py as f32 + 1.002, 8.5));
        p.hunger = 15.0;
        p.exhaustion = 3.9;
        p.on_ground = true;
        let input = Input { forward: true, sprint: true, ..Default::default() };
        for _ in 0..30 {
            p.update(1.0 / 60.0, &w, input);
        }
        assert!((p.hunger - 14.0).abs() < 1e-5, "sprint exhaustion should cost 1 hunger: hunger={} exh={}", p.hunger, p.exhaustion);
        // creative mode never drains hunger
        p.mode = GameMode::Creative;
        p.hunger = 15.0;
        p.exhaustion = 0.0;
        for _ in 0..120 {
            p.update(1.0 / 60.0, &w, input);
        }
        assert!((p.hunger - 15.0).abs() < 1e-5);
    }

    #[test]
    fn sneaking_stops_at_ledge() {
        let (w, py) = ledge_world();
        let mut p = Player::new(Vec3::new(1.5, py as f32 + 1.002, 3.0));
        p.yaw = 0.0; // facing -Z, toward the z=0 edge
        for _ in 0..240 {
            p.update(1.0 / 60.0, &w, walk_input(true));
        }
        assert!(p.on_ground, "sneaking player should still be on the platform");
        assert!((p.pos.y - (py as f32 + 1.002)).abs() < 0.05, "sneaking player fell: y={}", p.pos.y);
        assert!(p.pos.z >= -0.02 && p.pos.z < 0.25, "sneaking player should stop at the edge, z={}", p.pos.z);
    }

    #[test]
    fn walking_without_sneak_falls_off_ledge() {
        let (w, py) = ledge_world();
        let mut p = Player::new(Vec3::new(1.5, py as f32 + 1.002, 3.0));
        p.yaw = 0.0;
        for _ in 0..240 {
            p.update(1.0 / 60.0, &w, walk_input(false));
        }
        assert!(p.pos.y < py as f32 - 3.0, "walking player should have fallen below the platform, y={}", p.pos.y);
        assert!(p.pos.z < -1.0, "walking player should have left the platform, z={}", p.pos.z);
    }

    #[test]
    fn can_swim_up_and_climb_out_onto_one_block_shore() {
        let (mut w, py) = flat_arena();
        // pool x 2..=5, z 2..=5: water from py-3..=py over a stone bed at py-4
        for z in 2..=5 {
            for x in 2..=5 {
                w.set_block(x, py, z, block::AIR);
                for y in (py - 4)..py {
                    w.set_block(x, y, z, if y == py - 4 { STONE } else { block::WATER });
                }
            }
        }
        // shore one block higher than the water surface (top at py+2)
        for z in 2..=6 {
            for x in 6..=11 {
                w.set_block(x, py + 1, z, STONE);
            }
        }
        let mut p = Player::new(Vec3::new(3.5, py as f32 - 2.0, 3.5));
        p.yaw = -std::f32::consts::FRAC_PI_2; // face +X toward the shore
        let input = Input { forward: true, jump: true, ..Default::default() };
        let mut climbed = false;
        for _ in 0..900 {
            p.update(1.0 / 60.0, &w, input);
            if p.pos.y >= py as f32 + 2.0 - 0.05 && p.pos.x > 5.8 && p.on_ground && !p.in_water {
                climbed = true;
                break;
            }
        }
        assert!(
            climbed,
            "player should climb out onto the raised shore, y={} x={} in_water={}",
            p.pos.y, p.pos.x, p.in_water
        );
    }

    #[test]
    fn armor_mitigates_damage_and_wears_out() {
        use crate::items::{armor_item, armor_durability, ARMOR_ITEM_BASE};
        let mut p = Player::new(Vec3::ZERO);
        // no armor: full damage
        p.health = 20.0;
        p.damage(10.0);
        assert!((p.health - 10.0).abs() < 1e-4);
        // full diamond set: 20 points -> 80% reduction
        p.health = 20.0;
        for k in 0..4u8 {
            p.inv.armor[k as usize] = Some(crate::items::ItemStack::new(armor_item(2, k), 1));
        }
        let before: Vec<u16> = p.inv.armor.iter().map(|s| s.unwrap().dur).collect();
        p.damage(10.0);
        assert!((p.health - 18.0).abs() < 1e-4, "expected 2 damage after 80% armor, hp={}", p.health);
        for (k, slot) in p.inv.armor.iter().enumerate() {
            assert_eq!(slot.unwrap().dur, before[k] - 1, "armor wears by 1 per hit");
        }
        // partial set: iron chestplate (6 points) = 24%
        p.inv.armor = [None; 4];
        p.inv.armor[1] = Some(crate::items::ItemStack::new(armor_item(1, 1), 1));
        p.health = 20.0;
        p.damage(10.0);
        assert!((p.health - (20.0 - 10.0 * 0.76)).abs() < 1e-3, "hp={}", p.health);
        // breaking: last durability point removes the piece
        p.health = 20.0;
        p.inv.armor[1] = Some(crate::items::ItemStack { id: armor_item(1, 1), count: 1, dur: 1, ench: 0 });
        p.damage(1.0);
        assert!(p.inv.armor[1].is_none(), "worn-out armor breaks and unequips");
        // wrong-kind piece in a slot gives no protection
        p.inv.armor = [None; 4];
        p.inv.armor[0] = Some(crate::items::ItemStack::new(armor_item(2, 3), 1)); // boots in helmet slot
        p.health = 20.0;
        p.damage(10.0);
        assert!((p.health - 10.0).abs() < 1e-4);
        // durability defaults
        assert_eq!(crate::items::ItemStack::new(armor_item(0, 0), 1).dur, armor_durability(0, 0));
        let _ = ARMOR_ITEM_BASE;
    }


    #[test]
    fn shield_halves_damage_and_wears_out() {
        let mut p = Player::new(Vec3::ZERO);
        p.inv.slots[5] = Some(crate::items::ItemStack::new(crate::items::ITEM_SHIELD, 1));
        p.health = 20.0;
        p.damage(10.0);
        assert!((p.health - 15.0).abs() < 1e-4, "shield should halve damage, hp={}", p.health);
        assert_eq!(p.inv.slots[5].unwrap().dur, crate::items::SHIELD_DURABILITY - 1);
        // last point of durability breaks the shield; the hit is still halved then removed
        p.inv.slots[5] = Some(crate::items::ItemStack { id: crate::items::ITEM_SHIELD, count: 1, dur: 1, ench: 0 });
        p.health = 20.0;
        p.damage(4.0);
        assert!((p.health - 18.0).abs() < 1e-4);
        assert!(p.inv.slots[5].is_none(), "worn-out shield breaks");
        p.health = 20.0;
        p.damage(4.0);
        assert!((p.health - 16.0).abs() < 1e-4, "without a shield damage is full");
    }

    #[test]
    fn rope_ladder_climbs_when_jump_is_held() {
        let (mut w, py) = flat_arena();
        for y in (py + 1)..=(py + 6) {
            w.set_block(8, y, 8, block::ROPE_LADDER);
        }
        let mut p = Player::new(Vec3::new(8.5, py as f32 + 1.002, 8.5));
        let start_y = p.pos.y;
        let climb = Input { jump: true, ..Default::default() };
        for _ in 0..120 {
            p.update(1.0 / 60.0, &w, climb);
        }
        assert!(p.pos.y > start_y + 2.5, "player should climb the rope ladder, y {} -> {}", start_y, p.pos.y);
        // releasing jump on the ladder makes the player slide slowly instead of dropping fast
        let top = p.pos.y;
        let hold = Input::default();
        for _ in 0..30 {
            p.update(1.0 / 60.0, &w, hold);
        }
        assert!(p.pos.y < top && p.pos.y > top - 1.2, "should slide gently on the ladder, y={}", p.pos.y);
    }

    #[test]
    fn leveling_and_skills_apply_effects() {
        let mut p = Player::new(Vec3::ZERO);
        assert_eq!(p.level, 0);
        assert_eq!(p.skill_points, 0);
        let first = Player::xp_needed(0);
        assert!(Player::xp_needed(5) > first);
        let gained = p.add_xp(first + 1.0);
        assert_eq!(gained, 1);
        assert_eq!(p.level, 1);
        assert_eq!(p.skill_points, 1);
        assert!(p.xp >= 0.0 && p.xp < Player::xp_needed(1));
        // Might: +1 melee damage per level
        let before = p.strength_bonus();
        p.skills[SKILL_MIGHT] = 3;
        assert!((p.strength_bonus() - before - 3.0).abs() < 0.01);
        // Toughness: -4% damage taken per level
        let mut a = Player::new(Vec3::ZERO);
        let mut b = Player::new(Vec3::ZERO);
        b.skills[SKILL_TOUGHNESS] = 5;
        a.damage(10.0);
        b.damage(10.0);
        assert!((b.health - a.health - 2.0).abs() < 0.05, "toughness: {} vs {}", a.health, b.health);
        // Efficiency & Fortune
        assert!((p.mining_mult() - 1.0).abs() < 0.001);
        p.skills[SKILL_EFFICIENCY] = 5;
        assert!((p.mining_mult() - 1.4).abs() < 0.01);
        p.skills[SKILL_FORTUNE] = 5;
        assert!((p.fortune_bonus() - 0.4).abs() < 0.01);
        // Recovery heals passively
        let mut w = World::new(1);
        w.ensure_chunk(0, 0);
        let mut r = Player::new(Vec3::new(8.5, 120.0, 8.5));
        r.mode = GameMode::Creative;
        r.flying = true;
        r.health = 10.0;
        r.skills[SKILL_RECOVERY] = 5;
        for _ in 0..30 {
            r.update(1.0 / 60.0, &w, Input::default());
        }
        assert!(r.health > 10.2, "recovery should heal: {}", r.health);
    }

    #[test]
    fn accessories_apply_passive_effects() {
        use crate::items::*;
        let mut p = Player::new(Vec3::ZERO);
        assert_eq!(accessory_kind(ITEM_RING_HASTE), Some(AccessoryKind::Ring));
        assert!(accessory_fits(0, ITEM_RING_HASTE));
        assert!(accessory_fits(1, ITEM_RING_STRENGTH));
        assert!(!accessory_fits(2, ITEM_RING_HASTE));
        assert!(accessory_fits(2, ITEM_AMULET_WARD));
        assert!(accessory_fits(3, ITEM_BELT_FEATHER));
        // ward amulet reduces incoming damage by 12%
        p.inv.accessories[2] = Some(ItemStack::new(ITEM_AMULET_WARD, 1));
        let h0 = p.health;
        p.damage(10.0);
        let took = h0 - p.health;
        assert!((took - 8.8).abs() < 0.1, "ward amulet damage {}", took);
        // ring of strength adds +1.5 melee damage
        p.inv.accessories[0] = Some(ItemStack::new(ITEM_RING_STRENGTH, 1));
        assert!((p.strength_bonus() - 1.5).abs() < 0.01);
        // amulet of regeneration heals over time
        let mut w = World::new(1);
        w.ensure_chunk(0, 0);
        let mut p2 = Player::new(Vec3::new(8.5, 120.0, 8.5));
        p2.mode = GameMode::Creative;
        p2.flying = true;
        p2.inv.accessories[2] = Some(ItemStack::new(ITEM_AMULET_REGEN, 1));
        p2.health = 10.0;
        for _ in 0..30 {
            p2.update(1.0 / 60.0, &w, Input::default());
        }
        assert!(p2.health > 10.1, "regen amulet should heal: {}", p2.health);
        // pause natural regen, then confirm the amulet keeps healing on its own
        let mut p3 = Player::new(Vec3::new(8.5, 120.0, 8.5));
        p3.mode = GameMode::Creative;
        p3.flying = true;
        p3.health = 10.0;
        for _ in 0..30 {
            p3.update(1.0 / 60.0, &w, Input::default());
        }
        assert!(p2.health > p3.health + 0.1, "amulet regen {} vs natural {}", p2.health, p3.health);
        // haste ring increases flying speed
        let mut p_a = Player::new(Vec3::new(8.5, 110.0, 8.5));
        let mut p_b = Player::new(Vec3::new(8.5, 110.0, 8.5));
        p_a.mode = GameMode::Creative;
        p_b.mode = GameMode::Creative;
        p_a.flying = true;
        p_b.flying = true;
        p_b.inv.accessories[0] = Some(ItemStack::new(ITEM_RING_HASTE, 1));
        let inp = Input { forward: true, ..Default::default() };
        for _ in 0..60 {
            p_a.update(1.0 / 60.0, &w, inp);
            p_b.update(1.0 / 60.0, &w, inp);
        }
        let da = (p_a.pos.x - 8.5).hypot(p_a.pos.z - 8.5);
        let db = (p_b.pos.x - 8.5).hypot(p_b.pos.z - 8.5);
        assert!(db > da * 1.08, "haste ring speed {} vs {}", db, da);
        // rune stones add melee damage bonuses
        p.inv.runes[0] = Some(ItemStack::new(ITEM_RUNE_FIRE, 1));
        assert!((p.rune_damage_bonus() - 2.0).abs() < 0.01);
        p.inv.runes[1] = Some(ItemStack::new(ITEM_RUNE_FROST, 1));
        p.inv.runes[2] = Some(ItemStack::new(ITEM_RUNE_STORM, 1));
        assert!((p.rune_damage_bonus() - 7.0).abs() < 0.01);
        // feather belt halves fall damage
        let mut wf = ledge_world();
        let (py, _) = (wf.1, wf.0.ensure_chunk(0, 0));
        let mut p_f = Player::new(Vec3::new(1.5, py as f32 + 14.0, 1.5));
        let mut p_n = Player::new(Vec3::new(1.5, py as f32 + 14.0, 1.5));
        p_f.inv.accessories[3] = Some(ItemStack::new(ITEM_BELT_FEATHER, 1));
        for _ in 0..180 {
            p_f.update(1.0 / 60.0, &wf.0, Input::default());
            p_n.update(1.0 / 60.0, &wf.0, Input::default());
        }
        assert!(p_f.health > p_n.health, "feather belt should reduce fall damage: {} vs {}", p_f.health, p_n.health);
    }

}
