// Ores by world seed, the game side: predicts the blocks X-Ray and Infinity Miner look for around the player, one chunk
// at a time on a thread, and draws X-Ray's boxes. Added as `game::remote::mors_seed_ores`.
use super::mors_seed::{current_seed, terrain};
use crate::game::Game;
use ::mors::core::modules::{infinity_miner, xray};
use ::mors::core::runtime;
use ::mors::core::scene::{Scene, Shape};
use ::mors::core::seed_esp::blocks::SeedBlocks;
use ::mors::core::seed_esp::structures::{END, NETHER, OVERWORLD};
use ::mors::core::seed_ores as ores;
use horizon_client::streaming::{ChunkGenerator as _, Proto};
use horizon_client::vanillagen::VanillaTerrain;
use horizon_world::registry::{BlockRegistry, BlockStateId};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct State {
    cache: SeedBlocks,
    /// X-Ray's boxes, found each tick.
    drawn: Vec<([i32; 3], u32)>,
    /// The terrain of this seed and dimension cannot be built.
    failed: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(|| State { cache: ores::cache(), ..State::default() }))
}

fn dim_id(game: &Game<'_>) -> &'static str {
    match game.dim.id() {
        NETHER => NETHER,
        END => END,
        _ => OVERWORLD,
    }
}

fn feet_chunk(at: [f64; 3]) -> [i32; 2] {
    [(at[0].floor() as i32) >> 4, (at[2].floor() as i32) >> 4]
}

/// The blocks of one chunk that are in `targets`, as the seed generates it.
pub(in crate::game) fn predict(
    terrain: &VanillaTerrain,
    registry: &BlockRegistry,
    chunk: [i32; 2],
    targets: &std::collections::BTreeSet<String>,
    limit: usize,
) -> Vec<([i32; 3], String)> {
    let mut worker = terrain.worker();
    worker.set_structures_only(false);
    let around = |x: i32, z: i32, i: usize| (x + i as i32 % 3 - 1, z + i as i32 / 3 - 1);
    let mut region: [Proto; 9] = std::array::from_fn(|i| {
        let (cx, cz) = around(chunk[0], chunk[1], i);
        terrain.proto(&mut worker, cx, cz)
    });
    terrain.decorate(&mut worker, &mut region);
    let [_, _, _, _, middle, ..] = region;
    let chunk = terrain.finish(middle);
    let mut hits = Vec::new();
    for p in chunk.blocks_where(|sid| registry.state(sid).is_some_and(|s| targets.contains(&s.name))) {
        let sid = BlockStateId(chunk.get(p.x & 15, p.y, p.z & 15));
        if let Some(s) = registry.state(sid) {
            hits.push(([p.x, p.y, p.z], s.name.clone()));
            if hits.len() >= limit {
                break;
            }
        }
    }
    hits
}

/// Each tick, also after Panic (the boxes go): what is wanted now, one more chunk, X-Ray's boxes.
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let (mut wanted, range, boxes) = runtime::with(|rt| {
        let r = &rt.registry;
        let mut wanted: Vec<String> = Vec::new();
        let mut range = 0;
        let mut boxes = Vec::new();
        if r.is_on(xray::ID) && r.bool(xray::ID, "by_seed") {
            boxes = ores::targets(r.list(xray::ID, "seed_blocks"));
            wanted.extend(boxes.iter().cloned());
            range = r.int(xray::ID, "seed_range").clamp(2, 12) as i32;
        }
        let m = infinity_miner::ID;
        if r.is_on(m) && r.bool(m, "by_seed") {
            wanted.extend(r.list(m, "blocks").iter().cloned());
            if r.bool(m, "repair") {
                wanted.extend(r.list(m, "repair_blocks").iter().cloned());
            }
            range = range.max(ores::MINER_RANGE);
        }
        (wanted, range, boxes)
    });
    wanted = ores::targets(&wanted);
    let at = game.player.as_ref().map(|p| [p.position.x, p.position.y, p.position.z]);
    let seed = (!wanted.is_empty()).then(current_seed).flatten();
    let (Some(at), Some(seed)) = (at, seed) else {
        state(|s| {
            s.cache.reset(None, OVERWORLD, Vec::new());
            s.drawn.clear();
            s.failed = false;
        });
        return;
    };
    let dim = dim_id(game);
    let center = feet_chunk(at);
    let job = state(|s| {
        if s.cache.seed != Some(seed) || s.cache.dimension != dim {
            s.failed = false;
        }
        s.cache.sync(Some(seed), dim, wanted.clone());
        s.cache.prune_far(center, range);
        if s.cache.busy || s.failed {
            return None;
        }
        let chunk = s.cache.next_chunk(center, range)?;
        s.cache.busy = true;
        Some((chunk, s.cache.generation, s.cache.max_per_chunk()))
    });
    if let Some((chunk, generation, limit)) = job {
        start(game, seed, dim, chunk, generation, limit, wanted);
    }
    let drawn = if boxes.is_empty() {
        Vec::new()
    } else {
        let found = nearest(game, &boxes, ores::DRAWN);
        found.into_iter().map(|(pos, id)| (pos, ores::color(&id))).collect()
    };
    state(|s| s.drawn = drawn);
}

fn start(
    game: &Game<'_>,
    seed: i64,
    dim: &'static str,
    chunk: [i32; 2],
    generation: u64,
    limit: usize,
    targets: Vec<String>,
) {
    let Some(built): Option<Arc<VanillaTerrain>> = terrain(game, seed, dim) else {
        state(|s| {
            s.cache.busy = false;
            s.failed = true;
        });
        return;
    };
    let registry = game.pack.assets.registry.clone();
    let targets = targets.into_iter().collect();
    std::thread::spawn(move || {
        let hits = predict(&built, &registry, chunk, &targets, limit);
        state(|s| {
            if s.cache.generation == generation {
                s.cache.busy = false;
                s.cache.put_chunk(chunk, hits);
            }
        });
    });
}

/// Whether the seed's ores around the player are still being found (false without a seed).
pub(in crate::game) fn pending(game: &Game<'_>) -> bool {
    let Some(seed) = current_seed() else { return false };
    let Some(p) = game.player.as_ref() else { return false };
    let center = feet_chunk([p.position.x, p.position.y, p.position.z]);
    let dim = dim_id(game);
    state(|s| {
        !s.failed && !(s.cache.seed == Some(seed) && s.cache.dimension == dim && ores::near_done(&s.cache, center))
    })
}

/// The nearest places the seed puts one of `list`'s blocks and the block may still be there.
pub(in crate::game) fn nearest(game: &Game<'_>, list: &[String], limit: usize) -> Vec<([i32; 3], String)> {
    let Some(p) = game.player.as_ref() else { return Vec::new() };
    let at = [p.position.x, p.position.y, p.position.z];
    let dim = dim_id(game);
    let ids = ores::targets(list);
    let hits = state(|s| {
        if s.cache.dimension != dim {
            return Vec::new();
        }
        s.cache.hits(at, |id| (ids.binary_search_by(|i| i.as_str().cmp(id)).is_ok(), false))
    });
    let registry = &game.pack.assets.registry;
    hits.into_iter()
        .filter(|h| {
            let [x, y, z] = h.pos;
            game.world.chunks.get_chunk(x >> 4, z >> 4).is_none()
                || registry.state(game.world.block(x, y, z)).is_some_and(|s| ores::may_be_there(&h.block_id, &s.name))
        })
        .take(limit)
        .map(|h| (h.pos, h.block_id))
        .collect()
}

/// X-Ray's boxes, seen through everything.
pub(in crate::game) fn scene(scene: &mut Scene) {
    if !runtime::with(|rt| rt.registry.is_on(xray::ID)) {
        return;
    }
    state(|s| {
        for &(pos, color) in &s.drawn {
            let min = pos.map(f64::from);
            let max = min.map(|v| v + 1.0);
            scene.add(Shape::Outline { min, max, color, width: 1.8 }, true);
            scene.add(Shape::Fill { min, max, color: (color & 0x00FF_FFFF) | 0x3000_0000 }, true);
        }
    });
}
