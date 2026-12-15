// Mobs: passive animals (pig, sheep, cow) and hostile zombies, with simple AI,
// AABB physics and box-model mesh building rendered through the terrain pipeline.

use glam::Vec3;
use crate::atlas::t;
use crate::block::{def, is_liquid, is_solid};
use crate::mesh::{Vertex, CORNERS, DIRS, FACE_SHADE, FLAT_UV, SIDE_UV, tile_uv};
use crate::noise::Rng;
use crate::player::{Player, PLAYER_HALF_WIDTH, PLAYER_HEIGHT};
use crate::world::World;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MobKind {
    Pig,
    Sheep,
    Cow,
    Zombie,
}

impl MobKind {
    pub fn index(self) -> u8 {
        match self {
            MobKind::Pig => 0,
            MobKind::Sheep => 1,
            MobKind::Cow => 2,
            MobKind::Zombie => 3,
        }
    }
    pub fn from_index(i: u8) -> Option<MobKind> {
        match i {
            0 => Some(MobKind::Pig),
            1 => Some(MobKind::Sheep),
            2 => Some(MobKind::Cow),
            3 => Some(MobKind::Zombie),
            _ => None,
        }
    }
    pub fn hostile(self) -> bool {
        matches!(self, MobKind::Zombie)
    }
    pub fn max_health(self) -> f32 {
        match self {
            MobKind::Pig => 10.0,
            MobKind::Sheep => 8.0,
            MobKind::Cow => 10.0,
            MobKind::Zombie => 20.0,
        }
    }
    pub fn half_width(self) -> f32 {
        match self {
            MobKind::Pig => 0.42,
            MobKind::Sheep => 0.45,
            MobKind::Cow => 0.5,
            MobKind::Zombie => 0.32,
        }
    }
    pub fn height(self) -> f32 {
        match self {
            MobKind::Pig => 0.95,
            MobKind::Sheep => 1.2,
            MobKind::Cow => 1.35,
            MobKind::Zombie => 1.85,
        }
    }
    pub fn speed(self) -> f32 {
        match self {
            MobKind::Pig => 1.3,
            MobKind::Sheep => 1.2,
            MobKind::Cow => 1.1,
            MobKind::Zombie => 2.5,
        }
    }
    pub fn body_color_tile(self) -> u8 {
        match self {
            MobKind::Pig => t::PIG_SKIN,
            MobKind::Sheep => t::SHEEP_WOOL,
            MobKind::Cow => t::COW_SKIN,
            MobKind::Zombie => t::ZOMBIE_SKIN,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            MobKind::Pig => "Pig",
            MobKind::Sheep => "Sheep",
            MobKind::Cow => "Cow",
            MobKind::Zombie => "Zombie",
        }
    }
}

#[derive(Clone, Copy)]
struct BoxDef {
    cx: f32,
    cy: f32,
    cz: f32,
    sx: f32,
    sy: f32,
    sz: f32,
    tile: u8,
    front: Option<u8>,
    /// swing group: 0 = static, 1/2 = alternating leg pairs
    swing: u8,
    pivot_y: f32,
}

fn boxes_for(kind: MobKind) -> Vec<BoxDef> {
    let bx = |cx, cy, cz, sx, sy, sz, tile, front, swing, pivot_y| BoxDef { cx, cy, cz, sx, sy, sz, tile, front, swing, pivot_y };
    match kind {
        MobKind::Pig => {
            let mut v = vec![
                bx(0.0, 0.56, 0.0, 0.62, 0.5, 0.95, t::PIG_SKIN, None, 0, 0.0),
                bx(0.0, 0.68, 0.64, 0.5, 0.48, 0.45, t::PIG_SKIN, Some(t::PIG_FACE), 0, 0.0),
            ];
            for (sx, sz, sw) in [(-0.2, 0.3, 1), (0.2, 0.3, 2), (-0.2, -0.3, 2), (0.2, -0.3, 1)] {
                v.push(bx(sx, 0.2, sz, 0.18, 0.4, 0.18, t::PIG_SKIN, None, sw, 0.4));
            }
            v
        }
        MobKind::Sheep => {
            let mut v = vec![
                bx(0.0, 0.76, 0.0, 0.72, 0.62, 1.0, t::SHEEP_WOOL, None, 0, 0.0),
                bx(0.0, 0.94, 0.64, 0.44, 0.44, 0.44, t::SHEEP_WOOL, Some(t::SHEEP_FACE), 0, 0.0),
            ];
            for (sx, sz, sw) in [(-0.23, 0.32, 1), (0.23, 0.32, 2), (-0.23, -0.32, 2), (0.23, -0.32, 1)] {
                v.push(bx(sx, 0.22, sz, 0.17, 0.44, 0.17, t::LEG_DARK, None, sw, 0.44));
            }
            v
        }
        MobKind::Cow => {
            let mut v = vec![
                bx(0.0, 0.86, 0.0, 0.78, 0.68, 1.15, t::COW_SKIN, None, 0, 0.0),
                bx(0.0, 1.02, 0.76, 0.48, 0.48, 0.45, t::COW_SKIN, Some(t::COW_FACE), 0, 0.0),
            ];
            for (sx, sz, sw) in [(-0.25, 0.38, 1), (0.25, 0.38, 2), (-0.25, -0.38, 2), (0.25, -0.38, 1)] {
                v.push(bx(sx, 0.25, sz, 0.2, 0.5, 0.2, t::COW_SKIN, None, sw, 0.5));
            }
            v
        }
        MobKind::Zombie => {
            let bx_ = |cx, cy, cz, sx, sy, sz, tile, front, swing, pivot_y| bx(cx, cy, cz, sx, sy, sz, tile, front, swing, pivot_y);
            vec![
                bx_(-0.13, 0.36, 0.0, 0.22, 0.72, 0.24, t::ZOMBIE_SKIN, None, 1, 0.72),
                bx_(0.13, 0.36, 0.0, 0.22, 0.72, 0.24, t::ZOMBIE_SKIN, None, 2, 0.72),
                bx_(0.0, 1.03, 0.0, 0.5, 0.66, 0.28, t::ZOMBIE_SKIN, None, 0, 0.0),
                bx_(0.34, 1.24, 0.3, 0.18, 0.18, 0.66, t::ZOMBIE_SKIN, None, 0, 0.0),
                bx_(-0.34, 1.24, 0.3, 0.18, 0.18, 0.66, t::ZOMBIE_SKIN, None, 0, 0.0),
                bx_(0.0, 1.58, 0.0, 0.48, 0.48, 0.48, t::ZOMBIE_SKIN, Some(t::ZOMBIE_FACE), 0, 0.0),
            ]
        }
    }
}

pub struct Mob {
    pub kind: MobKind,
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32, // forward = (sin(yaw), 0, cos(yaw))
    pub health: f32,
    pub on_ground: bool,
    pub wander_timer: f32,
    pub wander_dir: Vec3,
    pub walking: bool,
    pub walk_phase: f32,
    pub hurt_timer: f32,
    pub attack_cooldown: f32,
    pub flee_timer: f32,
    pub despawn_timer: f32,
}

impl Mob {
    pub fn new(kind: MobKind, pos: Vec3) -> Self {
        Self {
            kind,
            pos,
            vel: Vec3::ZERO,
            yaw: 0.0,
            health: kind.max_health(),
            on_ground: false,
            wander_timer: 0.0,
            wander_dir: Vec3::ZERO,
            walking: false,
            walk_phase: 0.0,
            hurt_timer: 0.0,
            attack_cooldown: 0.0,
            flee_timer: 0.0,
            despawn_timer: 0.0,
        }
    }

    pub fn forward(&self) -> Vec3 {
        Vec3::new(self.yaw.sin(), 0.0, self.yaw.cos())
    }
}

/// Serialized mob state (written into world.mcr).
pub struct MobSave {
    pub kind: MobKind,
    pub pos: Vec3,
    pub yaw: f32,
    pub health: f32,
}

impl MobSave {
    pub fn from_mob(m: &Mob) -> Self {
        Self { kind: m.kind, pos: m.pos, yaw: m.yaw, health: m.health }
    }
    pub fn into_mob(self) -> Mob {
        let mut m = Mob::new(self.kind, self.pos);
        m.yaw = self.yaw;
        m.health = self.health.clamp(0.1, self.kind.max_health());
        m
    }
    pub fn write(&self, out: &mut Vec<u8>) {
        out.push(self.kind.index());
        for v in [self.pos.x, self.pos.y, self.pos.z, self.yaw, self.health] {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    pub fn read(r: &mut crate::world::Cursor) -> Option<Self> {
        let kind = MobKind::from_index(r.u8()?)?;
        let pos = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
        let yaw = r.f32()?;
        let health = r.f32()?;
        if !pos.is_finite() || (pos.x.abs() > 1.0e7) || (pos.z.abs() > 1.0e7) || !health.is_finite() {
            return None;
        }
        Some(Self { kind, pos, yaw, health })
    }
}

fn solid_at(world: &World, x: f32, y: f32, z: f32) -> bool {
    is_solid(world.get_block(x.floor() as i32, y.floor() as i32, z.floor() as i32))
}

fn liquid_at(world: &World, p: Vec3) -> bool {
    is_liquid(world.get_block(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32))
}

/// Axis-separated AABB resolution. Returns true if horizontal movement was blocked.
fn move_mob(world: &World, pos: &mut Vec3, vel: &mut Vec3, hw: f32, h: f32, dt: f32, on_ground: &mut bool, can_step: bool) {
    const EPS: f32 = 0.001;
    let overlaps = |p: Vec3| -> bool {
        let x0 = (p.x - hw + EPS).floor() as i32;
        let x1 = (p.x + hw - EPS).floor() as i32;
        let y0 = (p.y + EPS).floor() as i32;
        let y1 = (p.y + h - EPS).floor() as i32;
        let z0 = (p.z - hw + EPS).floor() as i32;
        let z1 = (p.z + hw - EPS).floor() as i32;
        for by in y0..=y1 {
            for bz in z0..=z1 {
                for bx in x0..=x1 {
                    if is_solid(world.get_block(bx, by, bz)) {
                        return true;
                    }
                }
            }
        }
        false
    };

    // X
    let dx = vel.x * dt;
    if dx != 0.0 {
        let mut p = *pos;
        p.x += dx;
        if overlaps(p) {
            if can_step && *on_ground {
                let mut up = *pos;
                up.x += dx;
                up.y += 1.01;
                if !overlaps(up) {
                    *pos = up;
                } else {
                    vel.x = 0.0;
                }
            } else {
                vel.x = 0.0;
            }
        } else {
            pos.x = p.x;
        }
    }
    // Z
    let dz = vel.z * dt;
    if dz != 0.0 {
        let mut p = *pos;
        p.z += dz;
        if overlaps(p) {
            if can_step && *on_ground {
                let mut up = *pos;
                up.z += dz;
                up.y += 1.01;
                if !overlaps(up) {
                    *pos = up;
                } else {
                    vel.z = 0.0;
                }
            } else {
                vel.z = 0.0;
            }
        } else {
            pos.z = p.z;
        }
    }
    // Y
    let dy = vel.y * dt;
    let mut grounded = false;
    if dy != 0.0 {
        let mut p = *pos;
        p.y += dy;
        if overlaps(p) {
            if dy < 0.0 {
                // snap to top of the block below
                p.y = (pos.y.floor() + 0.0001).max(pos.y + dy);
                // refine using exact block top
                let mut best = p.y;
                let y_try = (pos.y + dy).floor() as i32;
                if is_solid(world.get_block(pos.x.floor() as i32, (pos.y + dy).floor() as i32, pos.z.floor() as i32)) {
                    best = (y_try + 1) as f32 + EPS;
                }
                p.y = best;
                grounded = true;
            } else {
                p.y = pos.y;
            }
            vel.y = 0.0;
        }
        *pos = p;
    }
    if !grounded && vel.y <= 0.0 {
        let below = solid_at(world, pos.x, pos.y - 0.06, pos.z) || solid_at(world, pos.x - hw * 0.7, pos.y - 0.06, pos.z) || solid_at(world, pos.x + hw * 0.7, pos.y - 0.06, pos.z);
        grounded = below;
    }
    *on_ground = grounded;
}

/// Advance all mobs, handle AI and player damage. Returns (kind, position) of mobs that died.
pub fn update_mobs(world: &World, mobs: &mut Vec<Mob>, player: &mut Player, dt: f32, rng: &mut Rng) -> Vec<(MobKind, Vec3)> {
    let player_feet = player.pos;
    let player_eye = player.eye();
    let player_target = player_feet + Vec3::new(0.0, PLAYER_HEIGHT * 0.5, 0.0);
    let daylight = world.daylight();

    for m in mobs.iter_mut() {
        m.hurt_timer = (m.hurt_timer - dt).max(0.0);
        m.attack_cooldown = (m.attack_cooldown - dt).max(0.0);
        m.flee_timer = (m.flee_timer - dt).max(0.0);

        let hw = m.kind.half_width();
        let h = m.kind.height();
        let to_player = player_feet - m.pos;
        let horiz_dist = (to_player.x * to_player.x + to_player.z * to_player.z).sqrt();
        let in_water = liquid_at(world, m.pos + Vec3::new(0.0, 0.2, 0.0));

        let mut wish = Vec3::ZERO;
        let speed = m.kind.speed();

        if m.kind.hostile() {
            // zombies burn away in full daylight (leaving smoke particles is skipped)
            if daylight > 0.85 && m.hurt_timer <= 0.0 {
                m.health -= dt * 3.0;
                m.hurt_timer = 0.3;
            }
            if horiz_dist < 22.0 && to_player.y.abs() < 8.0 && player.health > 0.0 {
                if horiz_dist > 0.8 {
                    wish = Vec3::new(to_player.x, 0.0, to_player.z).normalize();
                }
                // melee attack
                if horiz_dist < 1.5 && to_player.y.abs() < 1.8 && m.attack_cooldown <= 0.0 {
                    m.attack_cooldown = 1.0;
                    player.damage(2.0);
                    let kb = Vec3::new(to_player.x, 0.0, to_player.z).normalize_or_zero();
                    player.vel += kb * 4.5 + Vec3::new(0.0, 3.2, 0.0);
                    m.hurt_timer = 0.15;
                }
            } else {
                // idle wander
                m.wander_timer -= dt;
                if m.wander_timer <= 0.0 {
                    m.wander_timer = 2.0 + rng.f32() * 4.0;
                    let a = rng.f32() * std::f32::consts::TAU;
                    if rng.f32() < 0.5 {
                        m.wander_dir = Vec3::ZERO;
                    } else {
                        m.wander_dir = Vec3::new(a.cos(), 0.0, a.sin());
                    }
                }
                wish = m.wander_dir;
            }
        } else {
            // passive animals: wander or flee when hurt
            if m.flee_timer > 0.0 && m.hurt_timer > 0.0 || m.flee_timer > 0.0 {
                let away = Vec3::new(-to_player.x, 0.0, -to_player.z).normalize_or_zero();
                wish = away;
                m.flee_timer -= dt * 0.5;
            } else {
                m.wander_timer -= dt;
                if m.wander_timer <= 0.0 {
                    m.wander_timer = 2.5 + rng.f32() * 5.0;
                    if rng.f32() < 0.35 {
                        m.wander_dir = Vec3::ZERO;
                    } else {
                        let a = rng.f32() * std::f32::consts::TAU;
                        m.wander_dir = Vec3::new(a.cos(), 0.0, a.sin());
                    }
                }
                wish = m.wander_dir;
            }
        }

        let cur_speed = if m.flee_timer > 0.0 { speed * 2.2 } else if m.kind.hostile() { speed } else { speed };
        let target_vel = wish * cur_speed;
        let k = 1.0 - (-8.0 * dt).exp();
        m.vel.x += (target_vel.x - m.vel.x) * k;
        m.vel.z += (target_vel.z - m.vel.z) * k;

        if in_water {
            m.vel.y += (2.2 - m.vel.y) * (1.0 - (-4.0 * dt).exp());
        } else {
            m.vel.y = (m.vel.y - 28.0 * dt).max(-50.0);
        }

        // rotate toward movement / target
        let look = if wish.length_squared() > 0.01 {
            wish
        } else if m.kind.hostile() && horiz_dist < 22.0 {
            Vec3::new(to_player.x, 0.0, to_player.z)
        } else {
            Vec3::ZERO
        };
        if look.length_squared() > 0.001 {
            let target_yaw = look.x.atan2(look.z);
            let mut diff = target_yaw - m.yaw;
            while diff > std::f32::consts::PI {
                diff -= std::f32::consts::TAU;
            }
            while diff < -std::f32::consts::PI {
                diff += std::f32::consts::TAU;
            }
            m.yaw += diff * (1.0 - (-6.0 * dt).exp());
        }

        let mut og = m.on_ground;
        move_mob(world, &mut m.pos, &mut m.vel, hw, h, dt, &mut og, true);
        m.on_ground = og;

        let hs = (m.vel.x * m.vel.x + m.vel.z * m.vel.z).sqrt();
        let blocked = hs < cur_speed * 0.25 && wish.length_squared() > 0.1;
        m.walking = hs > 0.25;
        if m.walking {
            m.walk_phase += dt * (4.0 + hs * 2.2);
        }
        if blocked {
            if m.kind.hostile() && horiz_dist < 22.0 {
                // zombies stuck against a wall: jump
                if m.on_ground {
                    m.vel.y = 8.2;
                }
            } else {
                m.wander_timer = 0.0;
                if m.wander_dir.length_squared() > 0.0 {
                    // pick a fresh direction away from the obstacle
                    let a = m.yaw + std::f32::consts::FRAC_PI_2 + rng.f32() * std::f32::consts::PI;
                    m.wander_dir = Vec3::new(a.sin(), 0.0, a.cos());
                }
            }
        }
        // pushed out of the world safety
        if m.pos.y < -10.0 {
            m.health = 0.0;
        }
        let _ = player_eye;
        let _ = player_target;
    }

    // collect loot info for mobs that died this tick
    let killed: Vec<(MobKind, Vec3)> = mobs.iter().filter(|m| m.health <= 0.0).map(|m| (m.kind, m.pos)).collect();
    // remove dead or far-away mobs
    mobs.retain(|m| {
        if m.health <= 0.0 {
            return false;
        }
        let d = m.pos.distance(player_feet);
        if m.kind.hostile() {
            d < 70.0
        } else {
            d < 96.0
        }
    });
    killed
}

/// Ray vs expanded mob AABB. Returns distance if hit.
pub fn ray_mob(mob: &Mob, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<f32> {
    let hw = mob.kind.half_width() + 0.12;
    let h = mob.kind.height();
    let min = Vec3::new(mob.pos.x - hw, mob.pos.y, mob.pos.z - hw);
    let max = Vec3::new(mob.pos.x + hw, mob.pos.y + h, mob.pos.z + hw);
    let mut tmin = 0.0f32;
    let mut tmax = max_dist;
    for a in 0..3 {
        let o = origin[a];
        let d = dir[a];
        let lo = min[a];
        let hi = max[a];
        if d.abs() < 1e-6 {
            if o < lo || o > hi {
                return None;
            }
        } else {
            let mut t1 = (lo - o) / d;
            let mut t2 = (hi - o) / d;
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
    if tmin >= 0.0 && tmin <= max_dist {
        Some(tmin)
    } else {
        None
    }
}

/// Try to spawn mobs around the player. Returns number spawned this tick.
pub fn try_spawn(world: &World, mobs: &mut Vec<Mob>, player_pos: Vec3, rng: &mut Rng, initial: bool) -> usize {
    let mut passive = 0;
    let mut hostile = 0;
    for m in mobs.iter() {
        if m.kind.hostile() { hostile += 1; } else { passive += 1; }
    }
    let daylight = world.daylight();
    let mut spawned = 0;
    let attempts = if initial { 14 } else { 4 };
    for _ in 0..attempts {
        let want_hostile = if initial { false } else { rng.f32() < if daylight < 0.3 { 0.6 } else { 0.0 } };
        if want_hostile {
            if hostile >= 5 {
                continue;
            }
        } else if passive >= 9 {
            continue;
        }
        let (min_r, max_r) = if initial { (7.0, 22.0) } else if want_hostile { (14.0, 40.0) } else { (16.0, 44.0) };
        let ang = rng.f32() * std::f32::consts::TAU;
        let r = min_r + rng.f32() * (max_r - min_r);
        let x = player_pos.x.floor() as i32 + (ang.cos() * r) as i32;
        let z = player_pos.z.floor() as i32 + (ang.sin() * r) as i32;
        if !world.is_loaded(x, z) {
            continue;
        }
        let Some(top_y) = world.highest_solid(x, z) else { continue };
        if top_y <= crate::world::SEA_LEVEL || top_y >= 118 {
            continue;
        }
        // leaves and canopies hide the real floor from highest_solid: walk down to the first
        // standable surface (two blocks of air above a solid ground block) within a short reach
        let ground_ok = |g: u8| matches!(
            g,
            crate::block::GRASS | crate::block::DIRT | crate::block::SAND | crate::block::SNOW
                | crate::block::SAVANNA_GRASS | crate::block::PODZOL | crate::block::RED_SAND
        );
        let mut found = None;
        let mut gy = top_y;
        for _ in 0..24 {
            if gy <= crate::world::SEA_LEVEL {
                break;
            }
            let g = world.get_block(x, gy, z);
            if g != crate::block::AIR
                && !is_liquid(g)
                && (want_hostile || ground_ok(g))
                && world.get_block(x, gy + 1, z) == crate::block::AIR
                && world.get_block(x, gy + 2, z) == crate::block::AIR
            {
                found = Some((gy, g));
                break;
            }
            gy -= 1;
        }
        let Some((gy, ground)) = found else { continue };
        let kind = if want_hostile {
            MobKind::Zombie
        } else {
            match rng.int(3) {
                0 => MobKind::Pig,
                1 => MobKind::Sheep,
                _ => MobKind::Cow,
            }
        };
        if !want_hostile {
            // don't spawn passive mobs on snow/desert for sheep/pig realism is skipped; any grass is fine
            if ground == crate::block::SAND && kind != MobKind::Pig {
                continue;
            }
        }
        let pos = Vec3::new(x as f32 + 0.5, gy as f32 + 1.02, z as f32 + 0.5);
        let mut m = Mob::new(kind, pos);
        m.yaw = rng.f32() * std::f32::consts::TAU;
        mobs.push(m);
        if kind.hostile() { hostile += 1; } else { passive += 1; }
        spawned += 1;
    }
    spawned
}

/// Spawn one zombie beside a monster spawner block (dungeon spawners call this on a timer).
pub fn spawn_zombie_near(world: &World, mobs: &mut Vec<Mob>, rng: &mut Rng, cx: i32, cy: i32, cz: i32) -> bool {
    for _ in 0..12 {
        let dx = rng.int(5) - 2;
        let dz = rng.int(5) - 2;
        if dx == 0 && dz == 0 {
            continue;
        }
        let (x, z) = (cx + dx, cz + dz);
        for y in (cy - 1)..=(cy + 1) {
            let ground = world.get_block(x, y - 1, z);
            if is_solid(ground)
                && !is_liquid(ground)
                && world.get_block(x, y, z) == crate::block::AIR
                && world.get_block(x, y + 1, z) == crate::block::AIR
            {
                let mut m = Mob::new(MobKind::Zombie, Vec3::new(x as f32 + 0.5, y as f32 + 0.02, z as f32 + 0.5));
                m.yaw = rng.f32() * std::f32::consts::TAU;
                mobs.push(m);
                return true;
            }
        }
    }
    false
}

/// Build vertices/indices for all mobs into the shared dynamic buffers.
pub fn build_mob_mesh(mobs: &[Mob], verts: &mut Vec<Vertex>, indices: &mut Vec<u32>) {
    verts.clear();
    indices.clear();
    for m in mobs {
        let boxes = boxes_for(m.kind);
        let sin_y = m.yaw.sin();
        let cos_y = m.yaw.cos();
        let hurt = m.hurt_timer > 0.0;
        let bright = if hurt { 1.35 } else { 1.0 };
        for b in &boxes {
            let swing = if b.swing != 0 && m.walking {
                let ph = m.walk_phase + if b.swing == 1 { 0.0 } else { std::f32::consts::PI };
                ph.sin() * 0.55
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
                        // rotate around the X axis through the pivot at the leg top
                        let py = ly - b.pivot_y;
                        let pz = lz - b.cz;
                        ly = b.pivot_y + py * cs - pz * sn;
                        lz = b.cz + py * sn + pz * cs;
                    }
                    // rotate around Y by yaw and translate to world
                    let wx = lx * cos_y + lz * sin_y;
                    let wz = -lx * sin_y + lz * cos_y;
                    lx = m.pos.x + wx;
                    lz = m.pos.z + wz;
                    ly += m.pos.y;
                    verts.push(Vertex {
                        pos: [lx, ly, lz],
                        uv: tile_uv(tile, uv_set[k][0], uv_set[k][1]),
                        light: FACE_SHADE[d] * bright,
                        wave: 0.0,
                    });
                }
                indices.extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
            }
        }
    }
    let _ = (DIRS, def, PLAYER_HALF_WIDTH);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::GRASS;
    use crate::world::World;

    fn flat_world() -> World {
        let mut w = World::new(42);
        w.ensure_chunk(0, 0);
        w
    }

    #[test]
    fn mob_mesh_is_valid_for_all_kinds() {
        for kind in [MobKind::Pig, MobKind::Sheep, MobKind::Cow, MobKind::Zombie] {
            let m = Mob::new(kind, Vec3::new(1.0, 70.0, 2.0));
            let mut v = Vec::new();
            let mut i = Vec::new();
            build_mob_mesh(&[m], &mut v, &mut i);
            let boxes = boxes_for(kind).len();
            assert_eq!(v.len(), boxes * 24);
            assert_eq!(i.len(), boxes * 36);
            assert!(v.iter().all(|x| x.pos.iter().all(|c| c.is_finite())));
            assert!(i.iter().all(|&x| (x as usize) < v.len()));
            assert!(v.iter().all(|x| x.uv[0] >= 0.0 && x.uv[0] <= 1.0 && x.uv[1] >= 0.0 && x.uv[1] <= 1.0));
        }
    }

    #[test]
    fn ray_hits_mob_box() {
        let m = Mob::new(MobKind::Cow, Vec3::new(0.0, 64.0, 0.0));
        let hit = ray_mob(&m, Vec3::new(0.0, 64.5, -4.0), Vec3::Z, 10.0);
        assert!(hit.is_some());
        let d = hit.unwrap();
        assert!(d > 2.0 && d < 4.0, "distance {d}");
        assert!(ray_mob(&m, Vec3::new(5.0, 64.5, -4.0), Vec3::Z, 10.0).is_none());
    }

    #[test]
    fn mob_lands_on_terrain_and_does_not_fall_through() {
        let world = flat_world();
        let col = world.column_info(4, 4);
        let gy = world.highest_solid(4, 4).unwrap_or(col.height);
        let mut mobs = vec![Mob::new(MobKind::Pig, Vec3::new(4.5, gy as f32 + 3.0, 4.5))];
        let mut player = Player::new(Vec3::new(28.0, gy as f32 + 2.0, 28.0));
        let mut rng = Rng::new(7);
        for _ in 0..180 {
            let _ = update_mobs(&world, &mut mobs, &mut player, 1.0 / 60.0, &mut rng);
        }
        assert_eq!(mobs.len(), 1);
        assert!(mobs[0].on_ground, "mob should be standing, y={}", mobs[0].pos.y);
        assert!(mobs[0].pos.y >= gy as f32, "mob fell through floor: y={} ground={}", mobs[0].pos.y, gy);
    }

    #[test]
    fn zombie_chases_and_hits_player() {
        let world = flat_world();
        let gy = world.highest_solid(6, 6).unwrap_or(70);
        let mut mobs = vec![Mob::new(MobKind::Zombie, Vec3::new(6.5, gy as f32 + 1.05, 6.5))];
        let mut player = Player::new(Vec3::new(9.5, gy as f32 + 1.05, 6.5));
        let mut rng = Rng::new(9);
        let hp0 = player.health;
        for _ in 0..240 {
            let _ = update_mobs(&world, &mut mobs, &mut player, 1.0 / 60.0, &mut rng);
        }
        assert!(player.health < hp0, "zombie should have damaged the player (hp {} -> {})", hp0, player.health);
    }

    #[test]
    fn spawns_find_ground() {
        let mut w = World::new(42);
        for dz in -3..=3 {
            for dx in -3..=3 {
                w.ensure_chunk(dx, dz);
            }
        }
        let mut mobs = Vec::new();
        let mut rng = Rng::new(123);
        let p = Vec3::new(8.0, 80.0, 8.0);
        let n = try_spawn(&w, &mut mobs, p, &mut rng, true);
        assert!(n > 0, "expected some initial passive spawns");
        assert!(mobs.iter().all(|m| !m.kind.hostile()));
        assert!(mobs.iter().all(|m| m.pos.y > 30.0));
        let _ = GRASS;
    }
}
