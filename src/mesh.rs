// Chunk meshing: culled cube faces with vertex AO, cross-shaped plants, water.

use std::collections::VecDeque;

use crate::atlas::COLS;
use crate::block::*;
use crate::noise::hash3;
use crate::world::{chunk_idx, World, CHUNK_SIZE, WORLD_HEIGHT};

pub const PAD: usize = CHUNK_SIZE + 2;
pub const ATLAS_COLS: f32 = COLS as f32;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    /// face shade * vertex AO (0..1)
    pub light: f32,
    pub wave: f32,
    /// skylight level 0..1 (15 = open sky)
    pub sky: f32,
    /// block light from torches / glow mushrooms, 0..1 (15 = at the source)
    pub blk: f32,
}

/// Blocks that stop light completely (opaque cubes). Plants, glass, water and leaves let it pass.
#[inline]
pub fn light_blocker(id: u8) -> bool {
    def(id).opaque
}

/// Light emitted by a block, Minecraft-style levels (0 = none).
#[inline]
pub fn light_emission(id: u8) -> u8 {
    match id {
        TORCH => 14,
        GLOW_MUSHROOM => 11,
        LAVA | LAVA_FLOW1 | LAVA_FLOW2 | LAVA_FLOW3 | LAVA_FLOW4 | LAVA_FALLING => 15,
        REDSTONE_LAMP_ON => 15,
        GLOWSTONE => 15,
        SEA_LANTERN => 15,
        TABLE_LAMP | FLOOR_LAMP => 12,
        GLOW_CRYSTAL => 13,
        FIRE => 15,
        NETHER_PORTAL => 11,
        REDSTONE_TORCH => 9,
        x if x >= MOD_BLOCK_BASE => crate::mods::mod_block_light(x),
        _ => 0,
    }
}

/// Flood-fill sky light and block light (0..15) over a `w x w x WORLD_HEIGHT` block grid
/// (index = (y * w + z) * w + x). Sky light is 15 straight down from the sky and loses one
/// level per step sideways; block light starts at emitters and loses one level per step.
pub fn compute_light(blocks: &[u8], w: usize) -> (Vec<u8>, Vec<u8>) {
    let h = WORLD_HEIGHT;
    let n = w * w * h;
    let mut sky = vec![0u8; n];
    let mut blk = vec![0u8; n];
    let idx = |x: usize, y: usize, z: usize| (y * w + z) * w + x;
    const D: [(i32, i32, i32); 6] = [(1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1)];

    // ---- sky light: full strength down every open column, then spread sideways ----
    let mut q: VecDeque<u32> = VecDeque::new();
    for z in 0..w {
        for x in 0..w {
            for y in (0..h).rev() {
                let b = blocks[idx(x, y, z)];
                if light_blocker(b) {
                    break;
                }
                sky[idx(x, y, z)] = 15;
                q.push_back(((y * w + z) * w + x) as u32);
            }
        }
    }
    while let Some(ci) = q.pop_front() {
        let lv = sky[ci as usize];
        if lv <= 1 {
            continue;
        }
        let x = (ci as usize) % w;
        let z = ((ci as usize) / w) % w;
        let y = (ci as usize) / (w * w);
        for (dx, dy, dz) in D {
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            let nz = z as i32 + dz;
            if nx < 0 || nx >= w as i32 || nz < 0 || nz >= w as i32 || ny < 0 || ny >= h as i32 {
                continue;
            }
            let ni = idx(nx as usize, ny as usize, nz as usize);
            if light_blocker(blocks[ni]) {
                continue;
            }
            // straight down from an open-sky cell keeps full strength
            let nl = if dy == -1 && lv == 15 { 15 } else { lv - 1 };
            if nl > sky[ni] {
                sky[ni] = nl;
                q.push_back(ni as u32);
            }
        }
    }

    // ---- block light: from torches, glow mushrooms and other emitters ----
    q.clear();
    for y in 0..h {
        for z in 0..w {
            for x in 0..w {
                let ni = idx(x, y, z);
                let e = light_emission(blocks[ni]);
                if e > 0 {
                    blk[ni] = e;
                    q.push_back(ni as u32);
                }
            }
        }
    }
    while let Some(ci) = q.pop_front() {
        let lv = blk[ci as usize];
        if lv <= 1 {
            continue;
        }
        let x = (ci as usize) % w;
        let z = ((ci as usize) / w) % w;
        let y = (ci as usize) / (w * w);
        for (dx, dy, dz) in D {
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            let nz = z as i32 + dz;
            if nx < 0 || nx >= w as i32 || nz < 0 || nz >= w as i32 || ny < 0 || ny >= h as i32 {
                continue;
            }
            let ni = idx(nx as usize, ny as usize, nz as usize);
            if light_blocker(blocks[ni]) {
                continue;
            }
            let nl = lv - 1;
            if nl > blk[ni] {
                blk[ni] = nl;
                q.push_back(ni as u32);
            }
        }
    }

    let _ = n;
    (sky, blk)
}

#[derive(Default)]
pub struct MeshData {
    pub opaque_v: Vec<Vertex>,
    pub opaque_i: Vec<u32>,
    /// indices at the start of `opaque_i` that cast sun shadows (solid cubes; plants & glass come after)
    pub shadow_i: u32,
    pub water_v: Vec<Vertex>,
    pub water_i: Vec<u32>,
}

impl MeshData {
    pub fn is_empty(&self) -> bool {
        self.opaque_i.is_empty() && self.water_i.is_empty()
    }
}

// Direction order: +X, -X, +Y, -Y, +Z, -Z
pub const DIRS: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

pub const CORNERS: [[[i32; 3]; 4]; 6] = [
    [[1, 0, 0], [1, 1, 0], [1, 1, 1], [1, 0, 1]], // +X
    [[0, 0, 1], [0, 1, 1], [0, 1, 0], [0, 0, 0]], // -X
    [[0, 1, 0], [0, 1, 1], [1, 1, 1], [1, 1, 0]], // +Y
    [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]], // -Y
    [[1, 0, 1], [1, 1, 1], [0, 1, 1], [0, 0, 1]], // +Z
    [[0, 0, 0], [0, 1, 0], [1, 1, 0], [1, 0, 0]], // -Z
];

pub const FACE_SHADE: [f32; 6] = [0.74, 0.74, 1.0, 0.48, 0.86, 0.86];

pub const SIDE_UV: [[f32; 2]; 4] = [[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]];
pub const FLAT_UV: [[f32; 2]; 4] = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];

#[inline]
fn lget(local: &[u8], x: i32, y: i32, z: i32) -> u8 {
    if y < 0 {
        return BEDROCK;
    }
    if y >= WORLD_HEIGHT as i32 || x < 0 || x >= PAD as i32 || z < 0 || z >= PAD as i32 {
        return AIR;
    }
    local[((y as usize * PAD + z as usize) * PAD + x as usize)]
}

#[inline]
fn ao_occluder(id: u8) -> bool {
    is_opaque(id)
}

#[inline]
fn face_visible(center: u8, neighbor: u8) -> bool {
    let ck = def(center).kind;
    let nk = def(neighbor).kind;
    match ck {
        BlockKind::Cube => match nk {
            BlockKind::Air | BlockKind::Plant | BlockKind::Liquid => true,
            BlockKind::Cube => {
                if neighbor == center {
                    false
                } else {
                    !is_opaque(neighbor)
                }
            }
        },
        BlockKind::Liquid => {
            if is_lava(center) {
                match nk {
                    BlockKind::Air | BlockKind::Plant => true,
                    // lava never draws a face against water: water draws it instead (no z-fight)
                    BlockKind::Liquid => !is_lava(neighbor) && false,
                    BlockKind::Cube => !is_opaque(neighbor),
                }
            } else {
                match nk {
                    BlockKind::Air | BlockKind::Plant => true,
                    // water shows its face against lava so the boundary is never a hole
                    BlockKind::Liquid => is_lava(neighbor),
                    _ => false,
                }
            }
        }
        _ => false,
    }
}

pub fn tile_uv(tile: u8, fu: f32, fv: f32) -> [f32; 2] {
    let col = (tile as f32 % ATLAS_COLS) as f32;
    let row = (tile as f32 / ATLAS_COLS).floor();
    [(col + fu) / ATLAS_COLS, (row + fv) / ATLAS_COLS]
}

/// Convenience wrapper: snapshot the chunk + neighbours from the world and mesh it.
#[allow(dead_code)]
pub fn build_chunk_mesh(world: &World, cx: i32, cz: i32) -> MeshData {
    let local = world.padded_snapshot(cx, cz);
    build_chunk_mesh_from_padded(cx, cz, &local)
}

/// Build a mesh from the 3x3 block arrays around (cx, cz). `neighbors` is row-major by
/// (dz, dx) with dx, dz in -1..=1; missing chunks are `None` (treated as air).
/// Pure function: safe to run on worker threads (no world access).
pub fn build_chunk_mesh_from_neighbors(cx: i32, cz: i32, neighbors: &[Option<Vec<u8>>; 9]) -> MeshData {
    let cs = CHUNK_SIZE as usize;
    // full 3x3 block window (48x48xH) for lighting: light travels up to 14 blocks, so even a
    // torch deep inside a neighbour chunk reaches the chunk being meshed
    let wide_w = cs * 3;
    let mut wide = vec![0u8; wide_w * wide_w * WORLD_HEIGHT];
    let mut present = [false; 9];
    for nz in 0..3usize {
        for nx in 0..3usize {
            let Some(blocks) = &neighbors[nz * 3 + nx] else { continue };
            if blocks.len() < cs * cs * WORLD_HEIGHT {
                continue;
            }
            present[nz * 3 + nx] = true;
            for y in 0..WORLD_HEIGHT {
                for lz in 0..cs {
                    let wz = nz * cs + lz;
                    let src = (y * cs + lz) * cs;
                    let dst = (y * wide_w + wz) * wide_w + nx * cs;
                    wide[dst..dst + cs].copy_from_slice(&blocks[src..src + cs]);
                }
            }
        }
    }
    // for lighting, neighbour chunks that are not generated yet act as solid rock, so daylight
    // does not pour in sideways from the edge of the loaded area
    let mut wide_light = wide.clone();
    if present.iter().any(|p| !p) {
        for nz in 0..3usize {
            for nx in 0..3usize {
                if present[nz * 3 + nx] {
                    continue;
                }
                for y in 0..WORLD_HEIGHT {
                    for lz in 0..cs {
                        let row = (y * wide_w + nz * cs + lz) * wide_w + nx * cs;
                        for v in &mut wide_light[row..row + cs] {
                            *v = STONE;
                        }
                    }
                }
            }
        }
    }
    let (sky_w, blk_w) = compute_light(&wide_light, wide_w);
    // padded 18-wide copies around the centre chunk (pad index p maps to wide index p + 15)
    let mut local = vec![0u8; PAD * PAD * WORLD_HEIGHT];
    let mut sky = vec![0u8; PAD * PAD * WORLD_HEIGHT];
    let mut blk = vec![0u8; PAD * PAD * WORLD_HEIGHT];
    for y in 0..WORLD_HEIGHT {
        for pz in 0..PAD {
            let wz = pz + 15;
            for px in 0..PAD {
                let wx = px + 15;
                let wi = (y * wide_w + wz) * wide_w + wx;
                let li = (y * PAD + pz) * PAD + px;
                local[li] = wide[wi];
                sky[li] = sky_w[wi];
                blk[li] = blk_w[wi];
            }
        }
    }
    mesh_from_padded_with_light(cx, cz, &local, &sky, &blk)
}

/// Mesh a chunk from a padded block snapshot (PAD x PAD x WORLD_HEIGHT). Light is computed on
/// the padded grid itself (used by tests and the convenience wrapper above).
pub fn build_chunk_mesh_from_padded(cx: i32, cz: i32, local: &[u8]) -> MeshData {
    let (sky, blk) = compute_light(local, PAD);
    mesh_from_padded_with_light(cx, cz, local, &sky, &blk)
}

fn mesh_from_padded_with_light(cx: i32, cz: i32, local: &[u8], sky_l: &[u8], blk_l: &[u8]) -> MeshData {
    let lsamp = |arr: &[u8], x: i32, y: i32, z: i32| -> f32 {
        if x < 0 || x >= PAD as i32 || z < 0 || z >= PAD as i32 || y < 0 || y >= WORLD_HEIGHT as i32 {
            0.0
        } else {
            arr[((y as usize * PAD) + z as usize) * PAD + x as usize] as f32 * (1.0 / 15.0)
        }
    };
    let mut mesh = MeshData::default();
    // plants and glass are collected separately so they can be appended after the shadow casters
    let mut plant_v: Vec<Vertex> = Vec::new();
    let mut plant_i: Vec<u32> = Vec::new();
    let mut glass_v: Vec<Vertex> = Vec::new();
    let mut glass_i: Vec<u32> = Vec::new();
    for y in 0..WORLD_HEIGHT as i32 {
        for lz in 0..CHUNK_SIZE as i32 {
            for lx in 0..CHUNK_SIZE as i32 {
                let px = lx + 1;
                let pz = lz + 1;
                let id = local[(y as usize * PAD + pz as usize) * PAD + px as usize];
                if id == AIR {
                    continue;
                }
                if matches!(
                    id,
                    OAK_SLAB | OAK_STAIRS | OAK_FENCE | OAK_TRAPDOOR | GLASS_PANE | TABLE | RAILS
                        | CHAIR | STOOL | WARDROBE | TABLE_LAMP | FLOOR_LAMP
                        | CARPET_RED | CARPET_BLUE | CARPET_GREEN | PAINTING
                        | HOPPER | CONVEYOR | SPRINKLER | HARVESTER | TRIAL_ALTAR
                        | REDSTONE_NOT | REDSTONE_AND | REDSTONE_OR
                        | SPIKE_TRAP | SPIKE_TRAP_ARMED
                        | PROX_SENSOR | PROX_SENSOR_ON | TOGGLE_OFF | TOGGLE_ON
                ) {
                    let sky = lsamp(sky_l, px, y, pz);
                    let blk = lsamp(blk_l, px, y, pz);
                    let (tv, ti) = if id == GLASS_PANE {
                        (&mut glass_v, &mut glass_i)
                    } else {
                        (&mut mesh.opaque_v, &mut mesh.opaque_i)
                    };
                    emit_shape(tv, ti, id, cx * 16 + lx, y, cz * 16 + lz, sky, blk);
                    continue;
                }
                let wx = cx * 16 + lx;
                let wz = cz * 16 + lz;
                let kind = def(id).kind;

                if kind == BlockKind::Plant {
                    emit_plant(&mut plant_v, &mut plant_i, id, wx, y, wz, lsamp(sky_l, px, y, pz), lsamp(blk_l, px, y, pz));
                    continue;
                }
                if kind != BlockKind::Cube && kind != BlockKind::Liquid {
                    continue;
                }
                let is_water = is_water(id);
                let is_lava_kind = is_lava(id);
                let is_leaves = matches!(id, OAK_LEAVES | BIRCH_LEAVES | CHERRY_LEAVES | JUNGLE_LEAVES | ACACIA_LEAVES);
                // wave attribute: 1.0 water, 2.0..3.0 wind sway (2.0 = fixed, 3.0 = full sway)
                // water_top: surface height of the block (flowing levels 1..7 are progressively lower)
                let (wave_val, water_top) = if is_water {
                    match id {
                        WATER => (1.0, 1.0f32),
                        FALLING_WATER => (0.0, 1.0),
                        _ => {
                            let l = water_level(id).unwrap_or(7);
                            (1.0, (8 - l) as f32 / 8.0)
                        }
                    }
                } else if is_lava_kind {
                    (0.0, 1.0)
                } else if is_leaves {
                    (2.3, 0.0)
                } else {
                    (0.0, 0.0)
                };

                for d in 0..6 {
                    let dv = DIRS[d];
                    let nb = lget(&local, px + dv[0], y + dv[1], pz + dv[2]);
                    if !face_visible(id, nb) {
                        continue;
                    }
                    let tile = match d {
                        2 => def(id).top,
                        3 => def(id).bottom,
                        _ => side_tile(id, d == 4),
                    };
                    let corners = CORNERS[d];
                    let base = [wx as f32, y as f32, wz as f32];
                    let mut ao = [1.0f32; 4];
                    let mut verts = [Vertex { pos: [0.0; 3], uv: [0.0; 2], light: 0.0, wave: wave_val, sky: 0.0, blk: 0.0 }; 4];
                    let axis = if dv[0] != 0 { 0 } else if dv[1] != 0 { 1 } else { 2 };
                    let (ua, va) = match axis { 0 => (1, 2), 1 => (0, 2), _ => (0, 1) };
                    // the open cell the face looks into: light is read from there
                    let (nbx, nby, nbz) = (px + dv[0], y + dv[1], pz + dv[2]);
                    for k in 0..4 {
                        let c = corners[k];
                        let mut vsky;
                        let mut vblk;
                        let light = if is_lava_kind {
                            vsky = 0.0;
                            vblk = 1.0;
                            FACE_SHADE[d] * 0.98
                        } else if is_water {
                            vsky = lsamp(sky_l, nbx, nby, nbz);
                            vblk = lsamp(blk_l, nbx, nby, nbz);
                            FACE_SHADE[d] * 0.98
                        } else {
                            let su = if c[ua] == 1 { 1 } else { -1 };
                            let sv = if c[va] == 1 { 1 } else { -1 };
                            let mut off1 = [0i32; 3];
                            off1[dv_axis(axis)] = dv[axis];
                            let mut off2 = off1;
                            let mut off3 = off1;
                            off1[ua] += su;
                            off2[va] += sv;
                            off3[ua] += su;
                            off3[va] += sv;
                            let s1 = ao_occluder(lget(&local, px + off1[0], y + off1[1], pz + off1[2]));
                            let s2 = ao_occluder(lget(&local, px + off2[0], y + off2[1], pz + off2[2]));
                            let cr = ao_occluder(lget(&local, px + off3[0], y + off3[1], pz + off3[2]));
                            let occ = if s1 && s2 {
                                0
                            } else {
                                s1 as u8 + s2 as u8 + cr as u8
                            };
                            let a = 1.0 - occ as f32 * 0.21;
                            ao[k] = a;
                            // smooth light: average the open cells around the face corner (the
                            // neighbouring cell, the two side cells and the diagonal corner)
                            let mut s_sum = lsamp(sky_l, nbx, nby, nbz);
                            let mut b_sum = lsamp(blk_l, nbx, nby, nbz);
                            let mut cnt = 1.0f32;
                            if !s1 {
                                s_sum += lsamp(sky_l, px + off1[0], y + off1[1], pz + off1[2]);
                                b_sum += lsamp(blk_l, px + off1[0], y + off1[1], pz + off1[2]);
                                cnt += 1.0;
                            }
                            if !s2 {
                                s_sum += lsamp(sky_l, px + off2[0], y + off2[1], pz + off2[2]);
                                b_sum += lsamp(blk_l, px + off2[0], y + off2[1], pz + off2[2]);
                                cnt += 1.0;
                            }
                            if !s1 && !s2 && !cr {
                                s_sum += lsamp(sky_l, px + off3[0], y + off3[1], pz + off3[2]);
                                b_sum += lsamp(blk_l, px + off3[0], y + off3[1], pz + off3[2]);
                                cnt += 1.0;
                            }
                            vsky = s_sum / cnt;
                            vblk = b_sum / cnt;
                            FACE_SHADE[d] * a
                        };
                        let uv0 = if d == 2 || d == 3 { FLAT_UV[k] } else { SIDE_UV[k] };
                        let dy = if is_water && c[1] == 1 { water_top } else { c[1] as f32 };
                        verts[k] = Vertex {
                            pos: [
                                base[0] + c[0] as f32,
                                base[1] + dy,
                                base[2] + c[2] as f32,
                            ],
                            uv: tile_uv(tile, uv0[0], uv0[1]),
                            light,
                            wave: wave_val,
                            sky: vsky,
                            blk: vblk,
                        };
                    }
                    let (vl, il) = if is_water {
                        (&mut mesh.water_v, &mut mesh.water_i)
                    } else if id == GLASS || is_lava_kind {
                        // lava joins the post-shadow append group: opaque draw, no sun shadow
                        (&mut glass_v, &mut glass_i)
                    } else {
                        (&mut mesh.opaque_v, &mut mesh.opaque_i)
                    };
                    let start = vl.len() as u32;
                    vl.extend_from_slice(&verts);
                    // choose the quad diagonal that keeps AO interpolation smooth
                    if ao[0] + ao[2] < ao[1] + ao[3] {
                        il.extend_from_slice(&[start + 1, start + 2, start + 3, start + 1, start + 3, start]);
                    } else {
                        il.extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
                    }
                }
            }
        }
    }
    // solid cubes first (shadow casters), then plants and glass
    mesh.shadow_i = mesh.opaque_i.len() as u32;
    let mut append = |src_v: &[Vertex], src_i: &[u32]| {
        let base = mesh.opaque_v.len() as u32;
        mesh.opaque_v.extend_from_slice(src_v);
        mesh.opaque_i.extend(src_i.iter().map(|x| x + base));
    };
    append(&plant_v, &plant_i);
    append(&glass_v, &glass_i);
    mesh
}

#[inline]
fn dv_axis(axis: usize) -> usize {
    axis
}

/// Emit one axis-aligned sub-box in block-local coordinates [0..1] with simple cell lighting.
fn emit_box(
    out_v: &mut Vec<Vertex>,
    out_i: &mut Vec<u32>,
    id: u8,
    wx: i32,
    y: i32,
    wz: i32,
    mn: [f32; 3],
    mx: [f32; 3],
    sky: f32,
    blk: f32,
) {
    let d_id = def(id);
    for d in 0..6 {
        let tile = match d {
            2 => d_id.top,
            3 => d_id.bottom,
            _ => d_id.side,
        };
        let corners = CORNERS[d];
        let uv_set = if d == 2 || d == 3 { FLAT_UV } else { SIDE_UV };
        let start = out_v.len() as u32;
        for k in 0..4 {
            let c = corners[k];
            out_v.push(Vertex {
                pos: [
                    wx as f32 + mn[0] + c[0] as f32 * (mx[0] - mn[0]),
                    y as f32 + mn[1] + c[1] as f32 * (mx[1] - mn[1]),
                    wz as f32 + mn[2] + c[2] as f32 * (mx[2] - mn[2]),
                ],
                uv: tile_uv(tile, uv_set[k][0], uv_set[k][1]),
                light: FACE_SHADE[d],
                wave: 0.0,
                sky,
                blk,
            });
        }
        out_i.extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
    }
}

/// Non-cube furniture and building shapes: slabs, stairs, fences, trapdoors, panes and tables.
fn emit_shape(
    out_v: &mut Vec<Vertex>,
    out_i: &mut Vec<u32>,
    id: u8,
    wx: i32,
    y: i32,
    wz: i32,
    sky: f32,
    blk: f32,
) {
    match id {
        OAK_SLAB => emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.0, 0.0], [1.0, 0.5, 1.0], sky, blk),
        OAK_STAIRS => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.0, 0.0], [1.0, 0.5, 1.0], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.5, 0.0], [0.5, 1.0, 1.0], sky, blk);
        }
        OAK_FENCE => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.375, 0.0, 0.375], [0.625, 1.0, 0.625], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.3, 0.4375], [1.0, 0.45, 0.5625], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.65, 0.4375], [1.0, 0.8, 0.5625], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.4375, 0.3, 0.0], [0.5625, 0.45, 1.0], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.4375, 0.65, 0.0], [0.5625, 0.8, 1.0], sky, blk);
        }
        OAK_TRAPDOOR => emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.0, 0.0], [1.0, 0.1875, 1.0], sky, blk),
        RAILS => emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.0, 0.0], [1.0, 0.12, 1.0], sky, blk),
        GLASS_PANE => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.0, 0.4375], [1.0, 1.0, 0.5625], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.4375, 0.0, 0.0], [0.5625, 1.0, 1.0], sky, blk);
        }
        TABLE => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.72, 0.0], [1.0, 0.86, 1.0], sky, blk);
            for (ox, oz) in [(0.08f32, 0.08f32), (0.8, 0.08), (0.08, 0.8), (0.8, 0.8)] {
                emit_box(out_v, out_i, id, wx, y, wz, [ox, 0.0, oz], [ox + 0.12, 0.72, oz + 0.12], sky, blk);
            }
        }
        CHAIR => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.2, 0.4, 0.2], [0.8, 0.48, 0.8], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.2, 0.48, 0.72], [0.8, 0.98, 0.82], sky, blk);
            for (ox, oz) in [(0.2f32, 0.2f32), (0.72, 0.2), (0.2, 0.72), (0.72, 0.72)] {
                emit_box(out_v, out_i, id, wx, y, wz, [ox, 0.0, oz], [ox + 0.08, 0.4, oz + 0.08], sky, blk);
            }
        }
        STOOL => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.22, 0.42, 0.22], [0.78, 0.5, 0.78], sky, blk);
            for (ox, oz) in [(0.25f32, 0.25f32), (0.68, 0.25), (0.25, 0.68), (0.68, 0.68)] {
                emit_box(out_v, out_i, id, wx, y, wz, [ox, 0.0, oz], [ox + 0.07, 0.42, oz + 0.07], sky, blk);
            }
        }
        WARDROBE => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.1, 0.0, 0.28], [0.9, 0.94, 0.72], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.05, 0.94, 0.22], [0.95, 1.0, 0.78], sky, blk);
            // two small door knobs on the front
            emit_box(out_v, out_i, id, wx, y, wz, [0.44, 0.48, 0.72], [0.47, 0.54, 0.76], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.53, 0.48, 0.72], [0.56, 0.54, 0.76], sky, blk);
        }
        TABLE_LAMP => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.32, 0.0, 0.32], [0.68, 0.08, 0.68], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.45, 0.08, 0.45], [0.55, 0.55, 0.55], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.2, 0.55, 0.2], [0.8, 0.86, 0.8], sky, blk);
        }
        FLOOR_LAMP => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.32, 0.0, 0.32], [0.68, 0.06, 0.68], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.46, 0.06, 0.46], [0.54, 0.86, 0.54], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.26, 0.72, 0.26], [0.74, 1.0, 0.74], sky, blk);
        }
        CARPET_RED | CARPET_BLUE | CARPET_GREEN => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.0, 0.0], [1.0, 0.06, 1.0], sky, blk);
        }
        PAINTING => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.06, 0.1, 0.44], [0.94, 0.9, 0.56], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.12, 0.0, 0.46], [0.88, 0.1, 0.54], sky, blk);
        }
        HOPPER => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.78, 0.0], [1.0, 1.0, 1.0], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.18, 0.36, 0.18], [0.82, 0.78, 0.82], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.34, 0.0, 0.34], [0.66, 0.36, 0.66], sky, blk);
        }
        CONVEYOR => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.0, 0.0], [1.0, 0.12, 1.0], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.0, 0.0], [1.0, 0.2, 0.07], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.0, 0.93], [1.0, 0.2, 1.0], sky, blk);
        }
        SPRINKLER => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.25, 0.0, 0.25], [0.75, 0.22, 0.75], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.44, 0.22, 0.44], [0.56, 0.7, 0.56], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.28, 0.7, 0.28], [0.72, 0.86, 0.72], sky, blk);
        }
        HARVESTER => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.38, 0.0, 0.38], [0.62, 0.8, 0.62], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.08, 0.8, 0.45], [0.92, 0.9, 0.55], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.45, 0.84, 0.08], [0.55, 0.94, 0.92], sky, blk);
        }
        TRIAL_ALTAR => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.15, 0.0, 0.15], [0.85, 0.72, 0.85], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.04, 0.72, 0.04], [0.96, 0.9, 0.96], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.3, 0.9, 0.3], [0.7, 0.98, 0.7], sky, blk);
        }
        REDSTONE_NOT | REDSTONE_AND | REDSTONE_OR | TOGGLE_OFF | TOGGLE_ON => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.0, 0.0], [1.0, 0.2, 1.0], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.38, 0.2, 0.38], [0.62, 0.52, 0.62], sky, blk);
        }
        PROX_SENSOR | PROX_SENSOR_ON => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.0, 0.0], [1.0, 0.24, 1.0], sky, blk);
            emit_box(out_v, out_i, id, wx, y, wz, [0.3, 0.24, 0.3], [0.7, 0.72, 0.7], sky, blk);
        }
        SPIKE_TRAP => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.0, 0.0], [1.0, 0.16, 1.0], sky, blk);
        }
        SPIKE_TRAP_ARMED => {
            emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.0, 0.0], [1.0, 0.16, 1.0], sky, blk);
            for (sx, sz) in [(0.18f32, 0.18f32), (0.68, 0.18), (0.18, 0.68), (0.68, 0.68), (0.44, 0.44)] {
                emit_box(out_v, out_i, id, wx, y, wz, [sx, 0.16, sz], [sx + 0.14, 0.58, sz + 0.14], sky, blk);
            }
        }
        _ => emit_box(out_v, out_i, id, wx, y, wz, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0], sky, blk),
    }
}

fn emit_plant(out_v: &mut Vec<Vertex>, out_i: &mut Vec<u32>, id: u8, wx: i32, y: i32, wz: i32, sky: f32, blk: f32) {
    let tile = def(id).side;
    let h = hash3(wx, y, wz, 555);
    let ox = (frand01(h & 0xffff) - 0.5) * 0.2;
    let oz = (frand01(h >> 16) - 0.5) * 0.2;
    // torches keep a sturdy height; other plants vary slightly
    let hgt = if id == TORCH { 0.92 } else { 0.85 + frand01(hash3(wx, y, wz, 556)) * 0.25 };
    let x = wx as f32 + ox;
    let z = wz as f32 + oz;
    let y0 = y as f32;
    let y1 = y as f32 + hgt;
    // two diagonal planes, each drawn double-sided
    let planes: [([f32; 3], [f32; 3], [f32; 3], [f32; 3]); 2] = [
        ([x + 0.1, y0, z + 0.1], [x + 0.1, y1, z + 0.1], [x + 0.9, y1, z + 0.9], [x + 0.9, y0, z + 0.9]),
        ([x + 0.9, y0, z + 0.1], [x + 0.9, y1, z + 0.1], [x + 0.1, y1, z + 0.9], [x + 0.1, y0, z + 0.9]),
    ];
    let uvs = SIDE_UV;
    for (pi, p) in planes.iter().enumerate() {
        let pts = [p.0, p.1, p.2, p.3];
        let start = out_v.len() as u32;
        for k in 0..4 {
            out_v.push(Vertex {
                pos: pts[k],
                uv: tile_uv(tile, uvs[k][0], uvs[k][1]),
                light: if k == 0 || k == 3 { 0.72 } else { 0.92 },
                // plants are pinned at the base (2.0) and sway at the top (3.0); torches stay put (2.0)
                wave: if id == TORCH || k == 0 || k == 3 { 2.0 } else { 3.0 },
                sky,
                blk,
            });
        }
        if pi == 0 {
            out_i.extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
            out_i.extend_from_slice(&[start, start + 2, start + 1, start, start + 3, start + 2]);
        } else {
            out_i.extend_from_slice(&[start, start + 2, start + 1, start, start + 3, start + 2]);
            out_i.extend_from_slice(&[start, start + 1, start + 2, start, start + 2, start + 3]);
        }
    }
}

#[inline]
fn frand01(h: u32) -> f32 {
    (h & 0xffff) as f32 / 65536.0
}

/// Preferred chunk column index helper (kept for save/load symmetry).
#[allow(dead_code)]
pub fn block_index(x: usize, y: usize, z: usize) -> usize {
    chunk_idx(x, y, z)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PAD-sized snapshot: stone floor at y=10 (top at y=11), bedrock at y=0, air elsewhere.
    fn flat_pad() -> Vec<u8> {
        let mut local = vec![AIR; PAD * PAD * WORLD_HEIGHT];
        for z in 0..PAD {
            for x in 0..PAD {
                local[(10 * PAD + z) * PAD + x] = STONE;
                local[z * PAD + x] = BEDROCK;
            }
        }
        local
    }
    fn set(local: &mut [u8], x: usize, y: usize, z: usize, id: u8) {
        local[(y * PAD + z) * PAD + x] = id;
    }
    fn at(arr: &[u8], x: usize, y: usize, z: usize) -> u8 {
        arr[(y * PAD + z) * PAD + x]
    }

    #[test]
    fn sky_and_block_light_propagate() {
        let mut local = flat_pad();
        // solid roof slab at y=20: everything below it is a dark cave
        for z in 0..PAD {
            for x in 0..PAD {
                set(&mut local, x, 20, z, STONE);
            }
        }
        set(&mut local, 9, 11, 9, TORCH);
        let (sky, blk) = compute_light(&local, PAD);
        assert_eq!(at(&sky, 9, 25, 9), 15, "open sky above the roof is 15");
        assert_eq!(at(&sky, 1, 11, 1), 0, "under the roof there is no sky light");
        assert_eq!(at(&sky, 9, 11, 9), 0);
        assert_eq!(at(&blk, 9, 11, 9), 14, "a torch emits 14");
        assert_eq!(at(&blk, 10, 11, 9), 13);
        assert_eq!(at(&blk, 11, 11, 9), 12);
        assert_eq!(at(&blk, 16, 11, 9), 7, "block light drops by one per step");
        assert_eq!(at(&blk, 1, 11, 1), 0, "light does not reach 16+ blocks away");
        assert_eq!(at(&blk, 9, 21, 9), 0, "the roof stops torch light going up");
        // glow mushroom: weaker emitter
        let mut local2 = flat_pad();
        for z in 0..PAD {
            for x in 0..PAD {
                set(&mut local2, x, 20, z, STONE);
            }
        }
        set(&mut local2, 8, 11, 8, GLOW_MUSHROOM);
        let (_, blk2) = compute_light(&local2, PAD);
        assert_eq!(at(&blk2, 8, 11, 8), 11);
        assert_eq!(at(&blk2, 9, 11, 8), 10);
    }

    #[test]
    fn mesh_bakes_light_into_vertices() {
        let mut local = flat_pad();
        for z in 0..PAD {
            for x in 0..PAD {
                set(&mut local, x, 20, z, STONE);
            }
        }
        set(&mut local, 4, 11, 4, TORCH); // world cell (3, 11, 3)
        let mesh = build_chunk_mesh_from_padded(0, 0, &local);
        assert!(!mesh.is_empty());
        let floor_verts: Vec<&Vertex> = mesh
            .opaque_v
            .iter()
            .filter(|v| (v.pos[1] - 11.0).abs() < 1e-4 && v.pos[0] >= 0.0 && v.pos[0] <= 16.5 && v.pos[2] >= 0.0 && v.pos[2] <= 16.5 && v.blk >= 0.0)
            .collect();
        assert!(!floor_verts.is_empty());
        // roofed: no floor vertex may receive sky light
        assert!(floor_verts.iter().all(|v| v.sky < 0.01), "roofed floor leaked sky light");
        // near the torch the floor is lit, far in the corner it is dark
        assert!(floor_verts.iter().any(|v| v.blk > 0.5), "floor near the torch should be lit by it");
        assert!(floor_verts.iter().any(|v| v.pos[0] > 12.0 && v.pos[2] > 12.0 && v.blk < 0.05), "far corner should stay dark");
        // the torch sprite itself carries its own emission
        assert!(mesh.opaque_v.iter().any(|v| v.blk > 0.9 && v.pos[1] > 11.0 && v.pos[1] < 12.0 && (v.pos[0] - 3.5).abs() < 0.6 && (v.pos[2] - 3.5).abs() < 0.6));
    }

    #[test]
    fn torch_light_crosses_chunk_borders() {
        let mut nbrs: [Option<Vec<u8>>; 9] = Default::default();
        for nz in 0..3 {
            for nx in 0..3 {
                let mut blocks = vec![AIR; CHUNK_SIZE * CHUNK_SIZE * WORLD_HEIGHT];
                for z in 0..CHUNK_SIZE {
                    for x in 0..CHUNK_SIZE {
                        blocks[chunk_idx(x, 10, z)] = STONE;
                        blocks[chunk_idx(x, 24, z)] = STONE; // roof
                    }
                }
                nbrs[nz * 3 + nx] = Some(blocks);
            }
        }
        // torch in the west neighbour chunk (local x=12, 4 blocks from the centre chunk's border)
        nbrs[4].as_mut().unwrap()[chunk_idx(12, 11, 8)] = TORCH;
        let mesh = build_chunk_mesh_from_neighbors(1, 1, &nbrs);
        let lit_west = mesh
            .opaque_v
            .iter()
            .filter(|v| (v.pos[1] - 11.0).abs() < 1e-4 && v.pos[0] <= 17.5 && v.pos[0] >= 15.5 && v.blk > 0.05)
            .count();
        assert!(lit_west > 0, "torch light from the neighbour chunk did not reach the centre chunk");
        // same world without the torch: nothing emits, nothing is sky-lit under the roof
        nbrs[4].as_mut().unwrap()[chunk_idx(12, 11, 8)] = AIR;
        let dark = build_chunk_mesh_from_neighbors(1, 1, &nbrs);
        let below_roof: Vec<&Vertex> = dark.opaque_v.iter().filter(|v| v.pos[1] < 20.0).collect();
        assert!(!below_roof.is_empty());
        assert!(below_roof.iter().all(|v| v.blk == 0.0), "no emitters -> no block light");
        assert!(below_roof.iter().all(|v| v.sky == 0.0), "roofed interior must stay dark from the sky");
    }

    #[test]
    fn lava_emits_light_and_meshes_as_self_lit_cubes() {
        assert_eq!(light_emission(LAVA), 15);
        assert_eq!(light_emission(LAVA_FLOW1), 15);
        // block light BFS: lava at (9, 11, 9) in a 20-wide window lights neighbours and decays
        let w = 20usize;
        let mut local = vec![STONE; w * w * WORLD_HEIGHT];
        let set = |local: &mut Vec<u8>, x: usize, y: usize, z: usize, id: u8| {
            local[(y * w + z) * w + x] = id;
        };
        let at = |arr: &Vec<u8>, x: usize, y: usize, z: usize| arr[(y * w + z) * w + x];
        for y in 9..13 {
            for z in 6..14 {
                for x in 6..14 {
                    set(&mut local, x, y, z, AIR);
                }
            }
        }
        set(&mut local, 9, 10, 9, LAVA);
        let (_sky, blk) = compute_light(&local, w);
        assert_eq!(at(&blk, 9, 10, 9), 15, "lava emits 15");
        assert_eq!(at(&blk, 10, 10, 9), 14, "block light decays by one per step");
        assert_eq!(at(&blk, 11, 10, 9), 13);
        assert!(at(&blk, 9, 11, 9) > 0, "light spreads upwards");

        // mesh: lava block produces vertices in the non-shadow append group with blk = 1
        let mut chunk_blocks = vec![AIR; PAD * PAD * WORLD_HEIGHT];
        let put = |arr: &mut Vec<u8>, px: usize, y: usize, pz: usize, id: u8| {
            arr[(y * PAD + pz) * PAD + px] = id;
        };
        for pz in 5..12 {
            for px in 5..12 {
                put(&mut chunk_blocks, px, 10, pz, STONE);
                put(&mut chunk_blocks, px, 11, pz, AIR);
            }
        }
        put(&mut chunk_blocks, 8, 11, 8, LAVA);
        put(&mut chunk_blocks, 9, 11, 8, LAVA_FLOW2);
        let mesh = build_chunk_mesh_from_padded(0, 0, &chunk_blocks);
        let shadow = mesh.shadow_i as usize;
        // the lava tile occupies col 3, row 9 of the 16x16 atlas
        let lc = (crate::atlas::t::LAVA % COLS as u8) as f32 / COLS as f32;
        let lr = (crate::atlas::t::LAVA / COLS as u8) as f32 / COLS as f32;
        let is_lava_uv = |uv: [f32; 2]| -> bool {
            uv[0] >= lc - 1e-3 && uv[0] <= lc + 1.0 / COLS as f32 + 1e-3 && uv[1] >= lr - 1e-3 && uv[1] <= lr + 1.0 / COLS as f32 + 1e-3
        };
        let mut lava_verts = 0;
        for v in mesh.opaque_v.iter() {
            if is_lava_uv(v.uv) {
                lava_verts += 1;
                assert_eq!(v.blk, 1.0, "lava vertices are fully self-lit");
                assert_eq!(v.sky, 0.0);
                assert_eq!(v.wave, 0.0);
            }
        }
        assert!(lava_verts >= 12, "expected lava cube faces, got {} vertices", lava_verts);
        assert!(mesh.opaque_i.len() >= shadow);
        // lava indices must all sit in the post-shadow region (lava casts no sun shadow)
        let lava_in_shadow = mesh.opaque_i[..shadow]
            .iter()
            .filter(|&&i| is_lava_uv(mesh.opaque_v[i as usize].uv))
            .count();
        let lava_after = mesh.opaque_i[shadow..]
            .iter()
            .filter(|&&i| is_lava_uv(mesh.opaque_v[i as usize].uv))
            .count();
        assert_eq!(lava_in_shadow, 0, "lava must not cast sun shadows");
        assert!(lava_after > 0, "lava indices must exist after the shadow split");
    }


    #[test]
    fn furniture_shapes_and_lamp_light() {
        assert_eq!(light_emission(TABLE_LAMP), 12);
        assert_eq!(light_emission(FLOOR_LAMP), 12);
        for id in [CHAIR, STOOL, WARDROBE, TABLE_LAMP, FLOOR_LAMP, CARPET_RED, CARPET_BLUE, CARPET_GREEN, PAINTING] {
            let (mut v, mut i) = (Vec::new(), Vec::new());
            emit_shape(&mut v, &mut i, id, 0, 0, 0, 1.0, 0.0);
            assert!(!v.is_empty() && !i.is_empty(), "furniture {id} emitted no geometry");
            assert!(v.iter().all(|vtx| vtx.pos[1] >= -0.001 && vtx.pos[1] <= 1.001));
        }
        let (mut v, mut i) = (Vec::new(), Vec::new());
        emit_shape(&mut v, &mut i, CARPET_RED, 0, 0, 0, 1.0, 0.0);
        assert!(v.iter().all(|vtx| vtx.pos[1] <= 0.061), "carpet should be thin");
        for id in [HOPPER, CONVEYOR, SPRINKLER, HARVESTER, TRIAL_ALTAR] {
            let (mut v, mut i) = (Vec::new(), Vec::new());
            emit_shape(&mut v, &mut i, id, 0, 0, 0, 1.0, 0.0);
            assert!(!v.is_empty() && !i.is_empty(), "automation block {id} emitted no geometry");
            assert!(v.iter().all(|vtx| vtx.pos[1] >= -0.001 && vtx.pos[1] <= 1.001));
        }
    }

    #[test]
    fn redstone_emitters_light_map() {
        assert_eq!(light_emission(REDSTONE_TORCH), 9);
        assert_eq!(light_emission(REDSTONE_LAMP_ON), 15);
        assert_eq!(light_emission(REDSTONE_LAMP_OFF), 0);
        assert_eq!(light_emission(REDSTONE_ORE), 0);
        assert_eq!(light_emission(GLOWSTONE), 15);
        assert_eq!(light_emission(SEA_LANTERN), 15);
        assert_eq!(light_emission(NETHER_PORTAL), 11);
        assert_eq!(light_emission(FIRE), 15);
    }

}
