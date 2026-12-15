// Chunk meshing: culled cube faces with vertex AO, cross-shaped plants, water.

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
    pub light: f32,
    pub wave: f32,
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
        BlockKind::Liquid => matches!(nk, BlockKind::Air | BlockKind::Plant),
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
    let mut local = vec![0u8; PAD * PAD * WORLD_HEIGHT];
    let cs = CHUNK_SIZE as i32;
    for nz in 0..3i32 {
        for nx in 0..3i32 {
            let Some(blocks) = &neighbors[(nz * 3 + nx) as usize] else { continue };
            if blocks.len() < cs as usize * cs as usize * WORLD_HEIGHT {
                continue;
            }
            for y in 0..WORLD_HEIGHT {
                for lz in 0..cs {
                    let pz = (nz - 1) * cs + lz + 1;
                    if pz < 0 || pz >= PAD as i32 {
                        continue;
                    }
                    for lx in 0..cs {
                        let px = (nx - 1) * cs + lx + 1;
                        if px < 0 || px >= PAD as i32 {
                            continue;
                        }
                        local[(y * PAD + pz as usize) * PAD + px as usize] =
                            blocks[(y * cs as usize + lz as usize) * cs as usize + lx as usize];
                    }
                }
            }
        }
    }
    build_chunk_mesh_from_padded(cx, cz, &local)
}

/// Mesh a chunk from a padded block snapshot (PAD x PAD x WORLD_HEIGHT).
/// Pure function: safe to run on worker threads.
pub fn build_chunk_mesh_from_padded(cx: i32, cz: i32, local: &[u8]) -> MeshData {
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
                let wx = cx * 16 + lx;
                let wz = cz * 16 + lz;
                let kind = def(id).kind;

                if kind == BlockKind::Plant {
                    emit_plant(&mut plant_v, &mut plant_i, id, wx, y, wz);
                    continue;
                }
                if kind != BlockKind::Cube && kind != BlockKind::Liquid {
                    continue;
                }
                let is_water = kind == BlockKind::Liquid;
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
                    let mut verts = [Vertex { pos: [0.0; 3], uv: [0.0; 2], light: 0.0, wave: wave_val }; 4];
                    let axis = if dv[0] != 0 { 0 } else if dv[1] != 0 { 1 } else { 2 };
                    let (ua, va) = match axis { 0 => (1, 2), 1 => (0, 2), _ => (0, 1) };
                    for k in 0..4 {
                        let c = corners[k];
                        let light = if is_water {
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
                        };
                    }
                    let (vl, il) = if is_water {
                        (&mut mesh.water_v, &mut mesh.water_i)
                    } else if id == GLASS {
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

fn emit_plant(out_v: &mut Vec<Vertex>, out_i: &mut Vec<u32>, id: u8, wx: i32, y: i32, wz: i32) {
    let tile = def(id).side;
    let h = hash3(wx, y, wz, 555);
    let ox = (frand01(h & 0xffff) - 0.5) * 0.2;
    let oz = (frand01(h >> 16) - 0.5) * 0.2;
    let hgt = 0.85 + frand01(hash3(wx, y, wz, 556)) * 0.25;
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
                // plants are pinned at the base (2.0) and sway at the top (3.0)
                wave: if k == 0 || k == 3 { 2.0 } else { 3.0 },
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
