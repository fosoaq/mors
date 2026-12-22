//! Loaded-chunk block scanning and arbitrary block prediction by world seed.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use super::structures::{BLOCK_PREFIX, HUNT, SHOW, SPAWNER_BLOCKS, block_center, distance, normalize_id};

/// Max blocks stored per chunk in loaded-chunk scans.
pub const BLOCKS_PER_CHUNK: usize = 512;
/// Max loaded-chunk blocks drawn at once, nearest first.
pub const BLOCKS_DRAWN: usize = 512;

/// Max predicted blocks stored per chunk from world-seed generation.
pub const SEED_BLOCKS_PER_CHUNK: usize = 32;
/// Max total seed-predicted blocks retained/shown around the player.
pub const SEED_BLOCKS_MAX: usize = 1024;
/// Max chunk radius for full terrain block generation by world seed (24 chunks = 384 blocks).
pub const SEED_BLOCK_RADIUS_MAX: i32 = 24;

/// Chunk-level cache for loaded-chunk blocks.
#[derive(Default)]
pub struct BlockScan {
    pub mask: Arc<[u8]>,
    pub made_from: Option<(Vec<String>, Vec<String>)>,
    #[allow(clippy::type_complexity, reason = "a one-off tuple shape; a named type would not read better")]
    pub chunks: HashMap<[i32; 2], (Vec<(u64, u32)>, Vec<([i32; 3], u32)>)>,
}

impl BlockScan {
    pub fn reset(&mut self) {
        self.chunks.clear();
    }
}

/// One seed-predicted block match ready for ESP drawing and Hunt targeting.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeedBlockHit {
    pub pos: [i32; 3],
    pub block_id: String,
    pub hunted: bool,
}

/// Arbitrary block prediction cache from world-seed chunk generation (`VanillaTerrain`).
#[derive(Default)]
pub struct SeedBlocks {
    pub seed: Option<i64>,
    pub dimension: &'static str,
    pub targets: Vec<String>,
    pub asked: BTreeSet<[i32; 2]>,
    pub chunks: HashMap<[i32; 2], Vec<([i32; 3], String)>>,
    pub suppressed: BTreeSet<[i32; 3]>,
    pub busy: bool,
    pub generation: u64,
    /// The most hits kept for one chunk and in all; 0 is Seed ESP's [`SEED_BLOCKS_PER_CHUNK`] and [`SEED_BLOCKS_MAX`].
    pub per_chunk: usize,
    pub total: usize,
}

impl SeedBlocks {
    pub fn reset(&mut self, seed: Option<i64>, dimension: &'static str, targets: Vec<String>) {
        self.seed = seed;
        self.dimension = dimension;
        self.targets = targets;
        self.asked.clear();
        self.chunks.clear();
        self.suppressed.clear();
        self.busy = false;
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn sync(&mut self, seed: Option<i64>, dimension: &'static str, targets: Vec<String>) {
        if self.seed != seed || self.dimension != dimension || self.targets != targets {
            self.reset(seed, dimension, targets);
        }
    }

    /// Evicts cached chunks that are well outside the active scan radius so moving across
    /// the world keeps discovering blocks around the player instead of stalling at the cap.
    pub fn prune_far(&mut self, center: [i32; 2], radius_chunks: i32) {
        let keep = radius_chunks.clamp(1, SEED_BLOCK_RADIUS_MAX) + 4;
        let keep2 = keep * keep;
        let near = |c: &[i32; 2]| {
            let dx = c[0] - center[0];
            let dz = c[1] - center[1];
            dx * dx + dz * dz <= keep2
        };
        self.asked.retain(near);
        self.chunks.retain(|c, _| near(c));
    }

    /// Nearest unasked chunk within `radius_chunks` of `center`, spiral outward.
    pub fn next_chunk(&self, center: [i32; 2], radius_chunks: i32) -> Option<[i32; 2]> {
        if self.targets.is_empty() || self.seed.is_none() || self.total_hits() >= self.max_total() {
            return None;
        }
        let r = radius_chunks.clamp(1, SEED_BLOCK_RADIUS_MAX);
        let mut best: Option<(i32, [i32; 2])> = None;
        for dx in -r..=r {
            for dz in -r..=r {
                let c = [center[0] + dx, center[1] + dz];
                if self.asked.contains(&c) {
                    continue;
                }
                let d2 = dx * dx + dz * dz;
                if best.is_none_or(|(b, _)| d2 < b) {
                    best = Some((d2, c));
                }
            }
        }
        best.map(|(_, c)| c)
    }

    pub fn max_per_chunk(&self) -> usize {
        if self.per_chunk == 0 { SEED_BLOCKS_PER_CHUNK } else { self.per_chunk }
    }

    fn max_total(&self) -> usize {
        if self.total == 0 { SEED_BLOCKS_MAX } else { self.total }
    }

    pub fn put_chunk(&mut self, chunk: [i32; 2], mut hits: Vec<([i32; 3], String)>) {
        self.asked.insert(chunk);
        hits.truncate(self.max_per_chunk());
        if hits.is_empty() {
            self.chunks.remove(&chunk);
        } else {
            self.chunks.insert(chunk, hits);
        }
    }

    /// Suppresses a predicted position when the loaded chunk proves it was mined/replaced.
    pub fn suppress(&mut self, pos: [i32; 3]) {
        self.suppressed.insert(pos);
    }

    /// Removes suppression if a block matches again.
    pub fn unsuppress(&mut self, pos: [i32; 3]) {
        self.suppressed.remove(&pos);
    }

    pub fn total_hits(&self) -> usize {
        self.chunks.values().map(Vec::len).sum()
    }

    /// Collects visible/hunted seed-predicted hits nearest `eye` first, up to `SEED_BLOCKS_MAX`.
    pub fn hits(&self, eye: [f64; 3], filter: impl Fn(&str) -> (bool, bool)) -> Vec<SeedBlockHit> {
        let mut out: Vec<(f64, SeedBlockHit)> = Vec::new();
        for list in self.chunks.values() {
            for (pos, id) in list {
                if self.suppressed.contains(pos) {
                    continue;
                }
                let (shown, hunted) = filter(id);
                if !shown && !hunted {
                    continue;
                }
                out.push((distance(eye, block_center(*pos)), SeedBlockHit { pos: *pos, block_id: id.clone(), hunted }));
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.truncate(self.max_total());
        out.into_iter().map(|(_, hit)| hit).collect()
    }
}

/// Extracts non-spawner chosen block IDs (`block:...`) eligible for full-chunk world-seed search.
/// Spawners and vaults are handled separately by `Foreseen`.
pub fn seed_block_targets<'a>(entries: impl IntoIterator<Item = &'a str>, spawners_from_seed: bool) -> Vec<String> {
    let mut set = BTreeSet::new();
    for entry in entries {
        if let Some(id) = entry.strip_prefix(BLOCK_PREFIX) {
            if !spawners_from_seed && SPAWNER_BLOCKS.contains(&id) {
                continue;
            }
            if let Some(norm) = normalize_id(id) {
                set.insert(norm);
            }
        }
    }
    set.into_iter().collect()
}

/// Builds a fast lookup table mapping each block state ID to `SHOW | HUNT`.
pub fn block_mask<'a>(
    states: impl Iterator<Item = &'a str>,
    shown: &BTreeSet<&str>,
    hunted: &BTreeSet<&str>,
) -> Arc<[u8]> {
    states
        .map(|name| (u8::from(shown.contains(name)) * SHOW) | (u8::from(hunted.contains(name)) * HUNT))
        .collect::<Vec<_>>()
        .into()
}

/// Chunks within `range` around `center`, nearest first.
pub fn chunks_around(center: [i32; 2], range: i32) -> Vec<[i32; 2]> {
    let mut chunks: Vec<[i32; 2]> =
        (-range..=range).flat_map(|dx| (-range..=range).map(move |dz| [center[0] + dx, center[1] + dz])).collect();
    chunks.sort_by_key(|c| (c[0] - center[0]).pow(2) + (c[1] - center[1]).pow(2));
    chunks
}
