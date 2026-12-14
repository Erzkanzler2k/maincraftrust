// Player state, first-person movement/collision, health and persistence.

use glam::Vec3;

use crate::block::{self, is_liquid, is_solid};
use crate::world::{Cursor, World};

pub const PLAYER_HALF_WIDTH: f32 = 0.3;
pub const PLAYER_HEIGHT: f32 = 1.8;
pub const EYE_HEIGHT: f32 = 1.62;
pub const GRAVITY: f32 = 28.0;
pub const JUMP_SPEED: f32 = 8.6;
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
    pub hotbar: [u8; 9],
    pub selected: usize,
    pub spawn: Vec3,
    pub fall_distance: f32,
    pub damage_flash: f32,
    pub regen_timer: f32,
    pub walk_phase: f32,
    pub view_bob: f32,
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
            hotbar: [
                block::GRASS, block::DIRT, block::STONE, block::COBBLE, block::OAK_PLANKS,
                block::OAK_LOG, block::GLASS, block::BRICKS, block::SAND,
            ],
            selected: 0,
            spawn,
            fall_distance: 0.0,
            damage_flash: 0.0,
            regen_timer: 0.0,
            walk_phase: 0.0,
            view_bob: 0.0,
        }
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

    pub fn damage(&mut self, amount: f32) {
        if amount <= 0.0 {
            return;
        }
        self.health = (self.health - amount).max(0.0);
        self.damage_flash = 0.5;
        self.regen_timer = 0.0;
    }

    pub fn respawn(&mut self) {
        self.pos = self.spawn;
        self.vel = Vec3::ZERO;
        self.health = self.max_health;
        self.flying = false;
        self.fall_distance = 0.0;
        self.damage_flash = 0.0;
    }

    pub fn update(&mut self, dt: f32, world: &World, input: Input) {
        // substep so large dt never tunnels through blocks
        let steps = if dt > 0.034 { 2 } else { 1 };
        let sub = dt / steps as f32;
        for _ in 0..steps {
            self.step(sub, world, input);
        }
        self.damage_flash = (self.damage_flash - dt).max(0.0);
        if self.health < self.max_health && self.health > 0.0 {
            self.regen_timer += dt;
            if self.regen_timer > 3.5 {
                self.regen_timer = 0.0;
                self.health = (self.health + 1.0).min(self.max_health);
            }
        } else {
            self.regen_timer = 0.0;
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
            self.respawn();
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

        // vertical
        if self.flying {
            let vy = (if input.jump { 1.0 } else { 0.0 } - if input.descend || input.sneak { 1.0 } else { 0.0 }) * speed * 0.9;
            let kk = 1.0 - (-10.0 * dt).exp();
            self.vel.y += (vy - self.vel.y) * kk;
            self.on_ground = false;
        } else if self.in_water {
            if input.jump {
                self.vel.y += (4.2 - self.vel.y) * (1.0 - (-8.0 * dt).exp());
            } else {
                self.vel.y -= 8.0 * dt;
                if self.vel.y < -3.2 {
                    self.vel.y = -3.2;
                }
            }
            self.fall_distance = 0.0;
        } else {
            if input.jump_pressed && self.on_ground {
                self.vel.y = JUMP_SPEED;
                self.on_ground = false;
            }
            self.vel.y = (self.vel.y - GRAVITY * dt).max(-55.0);
        }

        let edge_guard = input.sneak && self.on_ground && !self.flying && !self.in_water;
        let collided_ground = self.move_and_collide(world, dt, edge_guard);

        // fall damage
        if !self.flying && !self.in_water {
            if self.on_ground {
                if self.fall_distance > 3.6 {
                    let dmg = (self.fall_distance - 3.0) * 0.9;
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

        // safety: fell out of the world
        if self.pos.y < -20.0 {
            self.damage(100.0);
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
    pub hotbar: [u8; 9],
    pub selected: u8,
    pub spawn: Vec3,
}

impl PlayerSave {
    pub fn from_player(p: &Player) -> Self {
        Self {
            pos: p.pos,
            yaw: p.yaw,
            pitch: p.pitch,
            health: p.health,
            flying: p.flying,
            hotbar: p.hotbar,
            selected: p.selected as u8,
            spawn: p.spawn,
        }
    }
    pub fn apply(self, p: &mut Player) {
        p.pos = self.pos;
        p.yaw = self.yaw;
        p.pitch = self.pitch;
        p.health = self.health.clamp(1.0, p.max_health);
        p.flying = self.flying;
        p.hotbar = self.hotbar;
        p.selected = (self.selected as usize).min(8);
        p.spawn = self.spawn;
        p.vel = Vec3::ZERO;
    }
    pub fn write(&self, out: &mut Vec<u8>) {
        for v in [self.pos.x, self.pos.y, self.pos.z, self.yaw, self.pitch, self.health, self.spawn.x, self.spawn.y, self.spawn.z] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.push(self.flying as u8);
        out.extend_from_slice(&self.hotbar);
        out.push(self.selected);
    }
    pub fn read(r: &mut Cursor) -> Option<Self> {
        let pos = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
        let yaw = r.f32()?;
        let pitch = r.f32()?;
        let health = r.f32()?;
        let spawn = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
        let flying = r.u8()? != 0;
        let mut hotbar = [0u8; 9];
        for v in hotbar.iter_mut() {
            *v = r.u8()?;
        }
        let selected = r.u8()?;
        Some(Self { pos, yaw, pitch, health, flying, hotbar, selected, spawn })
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
}
