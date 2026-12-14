// Background workers: one thread generates chunks, one builds meshes.
// Communication only through std::sync::mpsc channels; no shared mutable state.

use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread::JoinHandle;

use crate::mesh::{self, MeshData};
use crate::world::{Chunk, World};

pub struct GenJob {
    pub world: u64,
    pub cx: i32,
    pub cz: i32,
    pub seed: u32,
    pub edits: Option<HashMap<u16, u8>>,
}

pub struct GenResult {
    pub world: u64,
    pub cx: i32,
    pub cz: i32,
    pub chunk: Chunk,
}

pub struct MeshJob {
    pub world: u64,
    pub cx: i32,
    pub cz: i32,
    /// block arrays of the 3x3 chunk neighbourhood (dx fastest), None = missing chunk
    pub neighbors: [Option<Vec<u8>>; 9],
}

pub struct MeshResult {
    pub world: u64,
    pub cx: i32,
    pub cz: i32,
    pub mesh: MeshData,
}

pub struct WorkerPool {
    gen_tx: Sender<GenJob>,
    pub gen_rx: Receiver<GenResult>,
    mesh_tx: Sender<MeshJob>,
    pub mesh_rx: Receiver<MeshResult>,
    _gen_handle: JoinHandle<()>,
    _mesh_handle: JoinHandle<()>,
}

impl WorkerPool {
    pub fn new() -> Self {
        let (gen_tx, gen_job_rx) = channel::<GenJob>();
        let (gen_res_tx, gen_rx) = channel::<GenResult>();
        let gen_handle = std::thread::Builder::new()
            .name("chunk-gen".into())
            .spawn(move || {
                while let Ok(job) = gen_job_rx.recv() {
                    let chunk = World::generate_chunk_standalone(job.seed, job.cx, job.cz, job.edits.as_ref());
                    if gen_res_tx.send(GenResult { world: job.world, cx: job.cx, cz: job.cz, chunk }).is_err() {
                        break;
                    }
                }
            })
            .expect("spawn chunk-gen thread");

        let (mesh_tx, mesh_job_rx) = channel::<MeshJob>();
        let (mesh_res_tx, mesh_rx) = channel::<MeshResult>();
        let mesh_handle = std::thread::Builder::new()
            .name("chunk-mesh".into())
            .spawn(move || {
                while let Ok(job) = mesh_job_rx.recv() {
                    // the padded snapshot is assembled here, off the main thread
                    let m = mesh::build_chunk_mesh_from_neighbors(job.cx, job.cz, &job.neighbors);
                    if mesh_res_tx.send(MeshResult { world: job.world, cx: job.cx, cz: job.cz, mesh: m }).is_err() {
                        break;
                    }
                }
            })
            .expect("spawn chunk-mesh thread");

        Self {
            gen_tx,
            gen_rx,
            mesh_tx,
            mesh_rx,
            _gen_handle: gen_handle,
            _mesh_handle: mesh_handle,
        }
    }

    pub fn submit_gen(&self, job: GenJob) {
        let _ = self.gen_tx.send(job);
    }

    pub fn submit_mesh(&self, job: MeshJob) {
        let _ = self.mesh_tx.send(job);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::{build_chunk_mesh_from_neighbors, build_chunk_mesh_from_padded};
    use std::time::Duration;

    fn neighbours_of(w: &World, cx: i32, cz: i32) -> [Option<Vec<u8>>; 9] {
        let mut n: [Option<Vec<u8>>; 9] = Default::default();
        for dz in -1..=1i32 {
            for dx in -1..=1i32 {
                n[((dz + 1) * 3 + (dx + 1)) as usize] = w.chunks.get(&(cx + dx, cz + dz)).map(|c| c.blocks.clone());
            }
        }
        n
    }

    #[test]
    fn worker_pool_matches_synchronous_pipeline() {
        let seed = 4242;
        let mut w = World::new(seed);
        w.ensure_chunk(2, -1);
        let sync_blocks = w.chunks[&(2, -1)].blocks.clone();

        let pool = WorkerPool::new();
        pool.submit_gen(GenJob { world: 0, cx: 2, cz: -1, seed, edits: None });
        let gen = pool.gen_rx.recv_timeout(Duration::from_secs(30)).expect("gen result");
        assert_eq!((gen.cx, gen.cz), (2, -1));
        assert_eq!(gen.chunk.blocks, sync_blocks, "background generation must match synchronous generation");

        let snapshot = w.padded_snapshot(2, -1);
        let sync_mesh = build_chunk_mesh_from_padded(2, -1, &snapshot);
        let nb = neighbours_of(&w, 2, -1);
        let nb_mesh = build_chunk_mesh_from_neighbors(2, -1, &nb);
        assert_eq!(nb_mesh.opaque_i, sync_mesh.opaque_i, "neighbour assembly must match padded snapshot");
        assert_eq!(nb_mesh.water_i, sync_mesh.water_i);
        pool.submit_mesh(MeshJob { world: 0, cx: 2, cz: -1, neighbors: nb });
        let mr = pool.mesh_rx.recv_timeout(Duration::from_secs(30)).expect("mesh result");
        assert_eq!((mr.cx, mr.cz), (2, -1));
        assert_eq!(mr.mesh.opaque_v.len(), sync_mesh.opaque_v.len());
        assert_eq!(mr.mesh.opaque_i, sync_mesh.opaque_i);
        assert_eq!(mr.mesh.water_i, sync_mesh.water_i);
    }

    #[test]
    fn worker_pool_applies_edits() {
        let seed = 99;
        let edits: HashMap<u16, u8> = HashMap::from([(crate::world::chunk_idx(3, 90, 4) as u16, crate::block::BRICKS)]);
        let pool = WorkerPool::new();
        pool.submit_gen(GenJob { world: 0, cx: 0, cz: 0, seed, edits: Some(edits) });
        let gen = pool.gen_rx.recv_timeout(Duration::from_secs(30)).expect("gen result");
        assert_eq!(gen.chunk.blocks[crate::world::chunk_idx(3, 90, 4)], crate::block::BRICKS);
    }
}
