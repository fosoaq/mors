// Seed Cracker, the game side: captures singleplayer save seed or server hashed_seed, scans
// End/Overworld/Nether clues, runs the background solver, persists seed_cracker.txt and seeds.txt,
// exposes cached VanillaTerrain for Seed ESP and Stealth Tunnel, and handles `.seed` commands.
// Added as `game::remote::mors_seed` so it can read `game.remote.hashed_seed` directly.

use crate::game::Game;
use ::mors::core::modules::seed_cracker;
use ::mors::core::runtime;
use ::mors::core::seed::{self, Kind, SeedAct, SeedState, SeedsFile, Source, crack};
use horizon_client::clipboard::Clipboard as _;
use horizon_client::extras::Corner;
use horizon_client::extras_hud::Corners;
use horizon_client::hud::HudBatch;
use horizon_client::text::Text;
use horizon_client::vanillagen::{TerrainResources, VanillaTerrain};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

const END: &str = "minecraft:the_end";
const OVERWORLD: &str = "minecraft:overworld";
const NETHER: &str = "minecraft:the_nether";

const SCAN_CITY: u8 = 0;
const SCAN_TEMPLE: u8 = 1;
const SCAN_FORTRESS: u8 = 2;
const SCAN_NETHER_BLOCKS: u8 = 3;
const SCAN_MINESHAFT: u8 = 4;
const SCAN_OVERWORLD_BLOCKS: u8 = 5;
const SECTIONS_PER_PASS: usize = 40;

const SAVE_FILE: &str = "seed_cracker.txt";

/// Integrated singleplayer seed published by the server thread (`mors_server_tick`).
static SAVE_SEED: AtomicI64 = AtomicI64::new(0);
static SAVE_SEED_SET: AtomicBool = AtomicBool::new(false);

/// Pending background crack completion queued off-thread and picked up on client tick.
enum CrackDone {
    Seed { hashed: i64, seed: i64 },
    NoSeed { hashed: i64 },
    TooMany { hashed: i64 },
}

static CRACK_PROGRESS: Mutex<Option<(i64, f32)>> = Mutex::new(None);
static CRACK_DONE: Mutex<Option<CrackDone>> = Mutex::new(None);

/// Shared cached `VanillaTerrain` instances keyed by `(seed, dim)` for Seed ESP and Stealth Tunnel.
static TERRAIN_CACHE: Mutex<Vec<((i64, String), Arc<VanillaTerrain>)>> = Mutex::new(Vec::new());

thread_local! {
    static IDS: RefCell<(usize, Vec<Kind>)> = const { RefCell::new((0, Vec::new())) };
    static TICKS: RefCell<u32> = const { RefCell::new(0) };
    static WRITTEN_SEEDS: RefCell<Option<String>> = const { RefCell::new(None) };
    static ASKED: RefCell<BTreeSet<i64>> = const { RefCell::new(BTreeSet::new()) };
    static ASK_WINDOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Called on every server tick (`native_lifecycle_server_tick_end`) to expose singleplayer seed.
pub(in crate::game) fn server_tick(game: &mut Game<'_>) {
    if game.serving.is_some() {
        SAVE_SEED.store(game.level.seed, Ordering::Relaxed);
        SAVE_SEED_SET.store(true, Ordering::Relaxed);
    }
}

/// Currently active world's raw 64-bit seed if known and Seed Cracker is enabled.
pub(in crate::game) fn current_seed() -> Option<i64> {
    runtime::try_with(|rt| {
        if !rt.registry.is_on(seed_cracker::ID) || rt.registry.panicked() {
            return None;
        }
        rt.modules.seed.current_seed()
    })
    .flatten()
}

/// Currently active world's hashed seed (even while raw seed is still unknown).
pub(in crate::game) fn current_hashed() -> Option<i64> {
    runtime::try_with(|rt| rt.modules.seed.current).flatten()
}

/// Shared `VanillaTerrain` for `(seed, dimension)`. Reuses integrated server terrain when active,
/// otherwise constructs and caches a `VanillaTerrain` (shared across Seed ESP and Stealth Tunnel).
pub(in crate::game) fn terrain(game: &Game<'_>, seed: i64, dim: &str) -> Option<Arc<VanillaTerrain>> {
    if let Some(integrated) = game.integrated.as_ref()
        && let Some(t) = integrated.terrain(dim)
    {
        return Some(t);
    }
    if let Ok(cache) = TERRAIN_CACHE.lock()
        && let Some((_, t)) = cache.iter().find(|((s, d), _)| *s == seed && d == dim)
    {
        return Some(t.clone());
    }
    let directory = game.options.resources.join("worldgen");
    let biomes = game.world_biomes.as_ref().unwrap_or_else(|| game.res.biomes());
    let resources = TerrainResources {
        data: Some(&game.pack.data_changes),
        dir: &directory,
        registry: game.pack.assets.registry,
        biomes,
        item_data: &game.res.core.item_data,
    };
    let built = match VanillaTerrain::for_dimension(resources, seed, dim) {
        Ok(t) => Arc::new(t),
        Err(err) => {
            log::warn!("Seed Cracker: failed to build VanillaTerrain for {dim}: {err}");
            return None;
        }
    };
    if let Ok(mut cache) = TERRAIN_CACHE.lock() {
        if !cache.iter().any(|((s, d), _)| *s == seed && d == dim) {
            if cache.len() >= 6 {
                cache.remove(0);
            }
            cache.push(((seed, dim.to_owned()), built.clone()));
        }
    }
    Some(built)
}

fn data_file(game: &Game<'_>, name: &str) -> std::path::PathBuf {
    game.native_data_dir(::mors::ID).join(name)
}

fn save_state(game: &Game<'_>, text: &str) {
    let path = data_file(game, SAVE_FILE);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let partial = path.with_extension("partial");
    if std::fs::write(&partial, text).and_then(|()| std::fs::rename(&partial, &path)).is_err() {
        log::warn!("Seed Cracker: could not write {}", path.display());
    }
}

fn write_seeds_file(game: &Game<'_>, text: String) {
    if WRITTEN_SEEDS.with_borrow(|w| w.as_deref() == Some(text.as_str())) {
        return;
    }
    let path = data_file(game, SeedsFile::NAME);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if std::fs::write(&path, &text).is_ok() {
        WRITTEN_SEEDS.with_borrow_mut(|w| *w = Some(text));
    }
}

fn ensure_loaded(game: &Game<'_>) {
    let needed = runtime::with(|rt| !rt.modules.seed.loaded);
    if !needed {
        return;
    }
    let text = std::fs::read_to_string(data_file(game, SAVE_FILE)).unwrap_or_default();
    runtime::with(|rt| {
        if !rt.modules.seed.loaded {
            rt.modules.seed.load_text(&text);
            rt.modules.seed.loaded = true;
        }
    });
}

fn flush_crack_events() {
    if let Ok(mut prog) = CRACK_PROGRESS.lock()
        && let Some((hashed, p)) = prog.take()
    {
        runtime::with(|rt| {
            if rt.modules.seed.current == Some(hashed)
                && matches!(rt.modules.seed.crack, Some(seed::CrackStatus::Running(_)))
            {
                rt.modules.seed.crack = Some(seed::CrackStatus::Running(p));
            }
        });
    }
    if let Ok(mut done) = CRACK_DONE.lock()
        && let Some(ev) = done.take()
    {
        runtime::with(|rt| {
            let s = &mut rt.modules.seed;
            if s.current
                != Some(match &ev {
                    CrackDone::Seed { hashed, .. } | CrackDone::NoSeed { hashed } | CrackDone::TooMany { hashed } => {
                        *hashed
                    }
                })
            {
                return;
            }
            match ev {
                CrackDone::Seed { hashed, seed } => {
                    if let Some(w) = s.worlds.get_mut(&hashed) {
                        w.set_seed(seed, Source::Cracked);
                    }
                    s.crack = None;
                    s.found = Some(seed);
                    s.dirty = true;
                }
                CrackDone::NoSeed { .. } => s.crack = Some(seed::CrackStatus::NoSeed),
                CrackDone::TooMany { .. } => s.crack = Some(seed::CrackStatus::TooMany),
            }
        });
    }
}

pub(in crate::game) fn ask_window() {
    ASK_WINDOW.set(true);
}

pub(in crate::game) fn take_window_ask() -> bool {
    ASK_WINDOW.replace(false)
}

pub(in crate::game) fn apply_acts(game: &mut Game<'_>, acts: Vec<SeedAct>) -> bool {
    let mut close = false;
    for act in acts {
        match act {
            SeedAct::Close => close = true,
            SeedAct::CopySeed(seed) => game.clipboard.set(&seed.to_string()),
            SeedAct::AskPaste => {
                let text = game.clipboard.text();
                runtime::with(|rt| {
                    let seed_state = &mut rt.modules.seed;
                    if let Some(w) = rt.modules.seed_window.as_mut() {
                        w.paste(&text, seed_state);
                    }
                });
            }
            SeedAct::Rescan => {}
            SeedAct::Forget => {
                runtime::with(|rt| rt.modules.seed.dirty = true);
            }
            SeedAct::Changed => {
                runtime::with(|rt| rt.modules.seed.dirty = true);
            }
        }
    }
    if runtime::with(|rt| rt.modules.seed.dirty) {
        let (saved, seeds) = runtime::with(|rt| {
            rt.modules.seed.dirty = false;
            (rt.modules.seed.save_text(), SeedsFile::write(&rt.modules.seed.worlds))
        });
        save_state(game, &saved);
        write_seeds_file(game, seeds);
    }
    close
}

/// Client tick hook called from `mors_bus::tick`.
pub(in crate::game) fn tick(game: &mut Game<'_>) {
    ensure_loaded(game);
    flush_crack_events();

    let (enabled, auto_crack, import_scx) = runtime::with(|rt| {
        let r = &rt.registry;
        (
            r.is_on(seed_cracker::ID) && !r.panicked(),
            r.bool(seed_cracker::ID, "auto_crack"),
            r.bool(seed_cracker::ID, "import_seedcrackerx"),
        )
    });
    if !enabled {
        SAVE_SEED_SET.store(false, Ordering::Relaxed);
        return;
    }

    let Some(player) = game.player.as_ref() else {
        if game.integrated.is_none() {
            SAVE_SEED_SET.store(false, Ordering::Relaxed);
        }
        return;
    };

    let save_seed =
        (game.integrated.is_some() && SAVE_SEED_SET.load(Ordering::Relaxed)).then(|| SAVE_SEED.load(Ordering::Relaxed));
    let hashed = match (save_seed, game.remote.as_ref()) {
        (Some(seed), _) => Some(horizon_core::biome::obfuscate_seed(seed)),
        (None, Some(remote)) => Some(remote.hashed_seed),
        _ => None,
    };

    runtime::with(|rt| {
        let s = &mut rt.modules.seed;
        if s.current != hashed {
            s.checked.clear();
            s.eye_lines.clear();
            s.crack = None;
            s.crack_key = 0;
            s.unchecked = None;
        }
        s.current = hashed;
        if let (Some(seed), Some(w)) = (save_seed, s.world()) {
            let changed = w.set_seed(seed, Source::Save);
            s.dirty |= changed;
        }
    });

    if let Some(h) = hashed {
        from_files(game, h, import_scx);
    }

    let at = [player.position.x, player.position.y, player.position.z];
    let dim = game.dim.id();
    if dim == OVERWORLD {
        track_eyes(game);
    }

    let due = TICKS.with_borrow_mut(|t| {
        *t = t.wrapping_add(1);
        *t % 20 == 0
    });
    if due {
        if dim == END {
            scan_end(game, at);
        } else if dim == OVERWORLD {
            scan_temples(game, at);
            scan_overworld(game, at);
        } else if dim == NETHER {
            scan_nether(game, at);
        }
        if auto_crack {
            start_crack(hashed);
        }
    }

    if let Some(seed) = runtime::with(|rt| rt.modules.seed.found.take()) {
        game.show_action_bar(Text::literal(format!("World seed found: {seed}")).with_color(0x55FF55));
        game.audio.play("minecraft:entity.player.levelup", None, 0.7, 1.4);
    }

    let flush = runtime::with(|rt| {
        if rt.modules.seed.dirty {
            rt.modules.seed.dirty = false;
            Some((rt.modules.seed.save_text(), SeedsFile::write(&rt.modules.seed.worlds)))
        } else {
            None
        }
    });
    if let Some((saved, seeds)) = flush {
        save_state(game, &saved);
        write_seeds_file(game, seeds);
    } else if due {
        let seeds = runtime::with(|rt| SeedsFile::write(&rt.modules.seed.worlds));
        write_seeds_file(game, seeds);
    }
}

fn from_files(game: &Game<'_>, hashed: i64, import_scx: bool) {
    if ASKED.with_borrow(|a| a.contains(&hashed)) {
        return;
    }
    ASKED.with_borrow_mut(|a| a.insert(hashed));
    if runtime::with(|rt| rt.modules.seed.current_seed().is_some()) {
        return;
    }
    let read = |path: std::path::PathBuf| std::fs::read_to_string(path).unwrap_or_default();
    let shared = SeedsFile::read(&read(data_file(game, SeedsFile::NAME))).into_iter().find(|(h, _, _)| *h == hashed);
    let found = shared.map(|(_, seed, source)| (seed, source)).or_else(|| {
        if !import_scx {
            return None;
        }
        let scx = read(game.native_data_dir("seedcrackerx").join("known_seeds.txt"));
        seed::read_seedcrackerx(&scx)
            .into_iter()
            .find(|(h, _)| *h == hashed)
            .map(|(_, seed)| (seed, Source::SeedCrackerX))
    });
    let Some((seed, source)) = found else {
        return;
    };
    runtime::with(|rt| {
        if let Some(w) = rt.modules.seed.world()
            && w.seed.is_none()
        {
            w.set_seed(seed, source);
            rt.modules.seed.found = Some(seed);
            rt.modules.seed.dirty = true;
        }
    });
}

fn track_eyes(game: &Game<'_>) {
    let eyes: Vec<(u32, [f64; 3], [f64; 3])> =
        game.end.eyes_tracked().map(|(id, origin, vel, _)| (id, origin, vel)).collect();
    runtime::with(|rt| {
        let s = &mut rt.modules.seed;
        s.eyes.retain(|id| eyes.iter().any(|(e, _, _)| e == id));
        for (id, at, velocity) in eyes {
            if s.eyes.contains(&id) {
                continue;
            }
            let (vx, vz) = (velocity[0], velocity[2]);
            let speed = (vx * vx + vz * vz).sqrt();
            if speed < 1e-3 {
                continue;
            }
            s.eyes.insert(id);
            s.eye_lines.push(seed::Line { from: [at[0], at[2]], dir: [vx / speed, vz / speed] });
            let keep = s.eye_lines.len().saturating_sub(4);
            s.eye_lines.drain(..keep);
        }
        if let Some([x, z]) = s.eye_guess_apart(0.2)
            && let Some(w) = s.world()
            && w.seed.is_none()
            && w.note_eye_stronghold([(x.floor() as i32).div_euclid(16), (z.floor() as i32).div_euclid(16)])
        {
            s.dirty = true;
        }
    });
}

fn kinds(game: &Game<'_>) -> Vec<Kind> {
    let states = &game.res.facts().states;
    IDS.with_borrow_mut(|(count, kinds)| {
        if *count != states.len() {
            *kinds = states.iter().map(|s| seed::kind_of_block(&s.name)).collect();
            *count = states.len();
        }
        kinds.clone()
    })
}

fn block_kind(game: &Game<'_>, kinds: &[Kind], x: i32, y: i32, z: i32) -> Kind {
    if game.world.chunks.get_chunk(x >> 4, z >> 4).is_none() {
        return Kind::Unloaded;
    }
    let id = game.world.block(x, y, z).0 as usize;
    kinds.get(id).copied().unwrap_or(Kind::Other)
}

fn loaded(game: &Game<'_>, c: [i32; 2]) -> bool {
    game.world.chunks.get_chunk(c[0], c[1]).is_some()
}

fn scan_end(game: &Game<'_>, at: [f64; 3]) {
    if runtime::with(|rt| rt.modules.seed.current_seed().is_some()) {
        return;
    }
    let kinds = kinds(game);
    let kind = |x, y, z| block_kind(game, &kinds, x, y, z);
    let spikes = horizon_world::worldgen::end_spike::spikes_for_seed(0);
    let mut pillars: [Option<Option<u8>>; 10] = [None; 10];
    for (i, spike) in spikes.iter().enumerate() {
        pillars[i] = seed::read_pillar([spike.center_x, spike.center_z], kind);
    }
    let (pcx, pcz) = ((at[0].floor() as i32) >> 4, (at[2].floor() as i32) >> 4);
    let mut found = Vec::new();
    let mut empty = Vec::new();
    let (known, checked) = runtime::with(|rt| {
        (rt.modules.seed.current_world().map(|w| w.cities.clone()).unwrap_or_default(), rt.modules.seed.checked.clone())
    });
    for dx in -16..=16 {
        for dz in -16..=16 {
            let c = [pcx + dx, pcz + dz];
            if known.contains(&c) || checked.contains(&(SCAN_CITY, c)) || !crack::END_CITIES.possible(c) {
                continue;
            }
            match seed::city_starts_in(c, kind) {
                Some(true) => found.push(c),
                Some(false) => empty.push(c),
                None => {}
            }
        }
    }
    let gateways = seed::gateway_mask(kind);
    runtime::with(|rt| {
        let s = &mut rt.modules.seed;
        s.checked.extend(empty.into_iter().map(|c| (SCAN_CITY, c)));
        let Some(w) = s.world() else {
            return;
        };
        let mut changed = false;
        for (slot, seen) in w.pillars.iter_mut().zip(pillars) {
            if let Some(seen) = seen
                && *slot != seen
            {
                *slot = seen;
                changed = true;
            }
        }
        for c in found {
            changed |= w.cities.insert(c);
        }
        if let Some(mask) = gateways
            && mask != 0
            && mask != w.gateways
        {
            w.gateways = mask;
            changed = true;
        }
        s.dirty |= changed;
    });
}

fn scan_temples(game: &Game<'_>, at: [f64; 3]) {
    if runtime::with(|rt| rt.modules.seed.current_seed().is_some()) {
        return;
    }
    let kinds = kinds(game);
    let kind = |x, y, z| block_kind(game, &kinds, x, y, z);
    let (pcx, pcz) = ((at[0].floor() as i32) >> 4, (at[2].floor() as i32) >> 4);
    let (known, checked) = runtime::with(|rt| {
        let known: BTreeSet<[i32; 2]> =
            rt.modules.seed.current_world().map(|w| w.temples.iter().map(|t| t.1).collect()).unwrap_or_default();
        (known, rt.modules.seed.checked.clone())
    });
    let (mut found, mut empty) = (Vec::new(), Vec::new());
    for dx in -16..=16 {
        for dz in -16..=16 {
            let c = [pcx + dx, pcz + dz];
            let possible = crack::DESERT_PYRAMIDS.possible(c) || crack::MONUMENTS.possible(c);
            if known.contains(&c) || checked.contains(&(SCAN_TEMPLE, c)) || !possible {
                continue;
            }
            match seed::temple_in(c, kind) {
                Some(Some(t)) => found.push((t.code(), c)),
                Some(None) => empty.push(c),
                None => {}
            }
        }
    }
    runtime::with(|rt| {
        let s = &mut rt.modules.seed;
        s.checked.extend(empty.into_iter().map(|c| (SCAN_TEMPLE, c)));
        if let Some(w) = s.world() {
            let mut changed = false;
            for t in found {
                changed |= w.temples.insert(t);
            }
            s.dirty |= changed;
        }
    });
}

fn unchecked(at: [f64; 3], what: u8, possible: impl Fn([i32; 2]) -> bool) -> Vec<[i32; 2]> {
    let (pcx, pcz) = ((at[0].floor() as i32) >> 4, (at[2].floor() as i32) >> 4);
    let checked = runtime::with(|rt| rt.modules.seed.checked.clone());
    let mut out: Vec<[i32; 2]> = (-16..=16)
        .flat_map(|dx| (-16..=16).map(move |dz| [pcx + dx, pcz + dz]))
        .filter(|&c| possible(c) && !checked.contains(&(what, c)))
        .collect();
    out.sort_by_key(|c| (c[0] - pcx).pow(2) + (c[1] - pcz).pow(2));
    out
}

fn read_chunk(
    game: &Game<'_>,
    kinds: &[Kind],
    c: [i32; 2],
    want: &[Kind],
    budget: &mut usize,
    found: &mut dyn FnMut(Kind, [i32; 3]),
) -> bool {
    let layout = game.world.layout();
    let wanted = |id: horizon_world::registry::BlockStateId| kinds.get(id.0 as usize).is_some_and(|k| want.contains(k));
    let (x0, z0) = (c[0] * 16, c[1] * 16);
    let mut y = layout.min_y();
    while y < layout.max_y() {
        if game.world.may_hold([x0, y, z0], [x0 + 15, y + 15, z0 + 15], wanted) {
            if *budget == 0 {
                return false;
            }
            *budget -= 1;
            for dy in 0..16 {
                for dx in 0..16 {
                    for dz in 0..16 {
                        let k = block_kind(game, kinds, x0 + dx, y + dy, z0 + dz);
                        if want.contains(&k) {
                            found(k, [x0 + dx, y + dy, z0 + dz]);
                        }
                    }
                }
            }
        }
        y += 16;
    }
    true
}

fn scan_overworld(game: &Game<'_>, at: [f64; 3]) {
    if runtime::with(|rt| rt.modules.seed.current_seed().is_some()) {
        return;
    }
    let kinds = kinds(game);
    let kind = |x, y, z| block_kind(game, &kinds, x, y, z);
    let mut mineshafts = Vec::new();
    let mut settled = Vec::new();
    for c in unchecked(at, SCAN_MINESHAFT, |_| true) {
        match seed::mineshaft_in(c, kind) {
            Some(true) => {
                mineshafts.push(c);
                settled.push((SCAN_MINESHAFT, c));
            }
            Some(false) => settled.push((SCAN_MINESHAFT, c)),
            None => {}
        }
    }
    let (mut crying, mut rooms) = (Vec::new(), Vec::new());
    let mut budget = SECTIONS_PER_PASS;
    for c in unchecked(at, SCAN_OVERWORLD_BLOCKS, |_| true) {
        if !loaded(game, c) {
            continue;
        }
        let want = [Kind::CryingObsidian, Kind::EndPortalFrame];
        let done = read_chunk(game, &kinds, c, &want, &mut budget, &mut |k, p| match k {
            Kind::CryingObsidian => crying.push([p[0], p[2]]),
            _ => rooms.push([p[0] >> 4, p[2] >> 4]),
        });
        if !done {
            break;
        }
        settled.push((SCAN_OVERWORLD_BLOCKS, c));
    }
    runtime::with(|rt| {
        let s = &mut rt.modules.seed;
        s.checked.extend(settled);
        let Some(w) = s.world() else {
            return;
        };
        let mut changed = false;
        for c in mineshafts {
            changed |= w.mineshafts.insert(c);
        }
        for b in crying {
            if w.crying.len() < seed::MAX_CRYING {
                changed |= w.crying.insert((seed::DIM_OVERWORLD, b));
            }
        }
        for c in rooms {
            changed |= w.note_portal_room(c);
        }
        s.dirty |= changed;
    });
}

fn scan_nether(game: &Game<'_>, at: [f64; 3]) {
    if runtime::with(|rt| rt.modules.seed.current_seed().is_some()) {
        return;
    }
    let kinds = kinds(game);
    let kind = |x, y, z| block_kind(game, &kinds, x, y, z);
    let mut fortresses = Vec::new();
    let mut settled = Vec::new();
    for c in unchecked(at, SCAN_FORTRESS, |c| crack::NETHER_COMPLEXES.possible(c)) {
        match seed::fortress_starts_in(c, kind) {
            Some(true) => {
                fortresses.push(c);
                settled.push((SCAN_FORTRESS, c));
            }
            Some(false) => settled.push((SCAN_FORTRESS, c)),
            None => {}
        }
    }
    let (mut crying, mut bastions) = (Vec::new(), Vec::new());
    let mut budget = SECTIONS_PER_PASS;
    for c in unchecked(at, SCAN_NETHER_BLOCKS, |_| true) {
        if !loaded(game, c) {
            continue;
        }
        let mut bricks = 0;
        let mut cry = Vec::new();
        let want = [Kind::CryingObsidian, Kind::BlackstoneBricks];
        let done = read_chunk(game, &kinds, c, &want, &mut budget, &mut |k, p| match k {
            Kind::CryingObsidian => cry.push([p[0], p[2]]),
            _ => bricks += 1,
        });
        if !done {
            break;
        }
        if bricks >= seed::BASTION_BRICKS {
            bastions.push(c);
        } else {
            crying.extend(cry);
        }
        settled.push((SCAN_NETHER_BLOCKS, c));
    }
    runtime::with(|rt| {
        let s = &mut rt.modules.seed;
        s.checked.extend(settled);
        let Some(w) = s.world() else {
            return;
        };
        let mut changed = false;
        for c in fortresses {
            changed |= w.fortresses.insert(c);
        }
        for c in bastions {
            changed |= w.bastions.insert(c);
        }
        for b in crying {
            if w.crying.len() < seed::MAX_CRYING {
                changed |= w.crying.insert((seed::DIM_NETHER, b));
            }
        }
        s.dirty |= changed;
    });
}

fn crack_key(pillars: &[Option<u8>; 10], clues: &[crack::Clue]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    pillars.hash(&mut h);
    format!("{clues:?}").hash(&mut h);
    h.finish()
}

fn start_crack(hashed: Option<i64>) {
    let Some(hashed) = hashed else {
        return;
    };
    let job = runtime::with(|rt| {
        let s = &mut rt.modules.seed;
        if matches!(s.crack, Some(seed::CrackStatus::Running(_))) {
            return None;
        }
        let (pillars, clues) = {
            let w = s.worlds.get(&hashed)?;
            if w.seed.is_some() {
                return None;
            }
            (w.pillars, w.clues())
        };
        if !crack::plan(&pillars, &clues).ready {
            return None;
        }
        let key = crack_key(&pillars, &clues);
        if s.crack.is_some() && s.crack_key == key {
            return None;
        }
        s.crack = Some(seed::CrackStatus::Running(0.0));
        s.crack_key = key;
        Some((pillars, clues))
    });
    let Some((pillars, clues)) = job else {
        return;
    };
    std::thread::spawn(move || {
        let threads = std::thread::available_parallelism().map_or(2, |n| n.get().saturating_sub(1).max(1));
        let progress = |part: f32| {
            if let Ok(mut guard) = CRACK_PROGRESS.lock() {
                *guard = Some((hashed, part));
            }
        };
        let outcome = crack::crack(&pillars, &clues, hashed, &horizon_core::biome::obfuscate_seed, threads, &progress);
        let done = match outcome {
            crack::Outcome::Seed(seed) => CrackDone::Seed { hashed, seed },
            crack::Outcome::NoSeed => CrackDone::NoSeed { hashed },
            crack::Outcome::TooMany => CrackDone::TooMany { hashed },
        };
        if let Ok(mut guard) = CRACK_DONE.lock() {
            *guard = Some(done);
        }
    });
}

/// Top-left HUD progress indicator while the world seed is unknown.
pub(in crate::game) fn hud(game: &Game<'_>, batch: &mut HudBatch, corners: &mut Corners) {
    let line = runtime::try_with(|rt| {
        if !rt.registry.is_on(seed_cracker::ID) || rt.registry.panicked() || !rt.registry.bool(seed_cracker::ID, "hud")
        {
            return String::new();
        }
        rt.modules.seed.status_line()
    })
    .unwrap_or_default();
    if line.is_empty() || game.player.is_none() {
        return;
    }
    if ![END, OVERWORLD, NETHER].contains(&game.dim.id()) {
        return;
    }
    let w = game.native_text_width(batch, &line) + 6.0;
    let h = 13.0;
    let (x, y) = corners.place(Corner::TopLeft, w, h);
    game.native_fill(batch, [x, y, w, h], 0x8000_0000);
    game.native_text(batch, &line, [x + 3.0, y + 2.5], 0xFFFF_FFFF, false);
}

/// Handles `.seed ...` commands from chat.
pub(in crate::game) fn command(game: &mut Game<'_>, args: &[&str]) -> Vec<String> {
    match args.first().map(|s| s.to_ascii_lowercase()).as_deref() {
        None | Some("show" | "status") => runtime::with(|rt| {
            let s = &rt.modules.seed;
            if let Some(w) = s.current_world() {
                if let Some(seed) = w.seed {
                    let src = ::mors::core::lang::tr(w.source.map_or("unknown", |src| src.label()));
                    return vec![::mors::core::lang::trf(
                        "Seed: {seed} ({src})",
                        &[("seed", &seed.to_string()), ("src", &src)],
                    )];
                }
                let (pct, clues, bits, ready) = s.progress_info();
                let sum = w.summary();
                return vec![
                    ::mors::core::lang::trf(
                        "Seed unknown ({pct}, {clues} clues, {bits} bits, ready={ready})",
                        &[
                            ("pct", &pct.to_string()),
                            ("clues", &clues.to_string()),
                            ("bits", &format!("{bits:.1}")),
                            ("ready", &::mors::core::lang::tr(if ready { "yes" } else { "no" })),
                        ],
                    ),
                    [
                        ::mors::core::lang::trf(
                            "End: {pillars}/10 pillars, {cities} cities, {gateways} gateways",
                            &[
                                ("pillars", &sum.pillars.to_string()),
                                ("cities", &sum.cities.to_string()),
                                ("gateways", &sum.gateways.to_string()),
                            ],
                        ),
                        ::mors::core::lang::trf(
                            "OW: {temples} temples, {monuments} monuments, {mineshafts} mineshafts",
                            &[
                                ("temples", &sum.temples.to_string()),
                                ("monuments", &sum.monuments.to_string()),
                                ("mineshafts", &sum.mineshafts.to_string()),
                            ],
                        ),
                        ::mors::core::lang::trf(
                            "Nether: {fortresses} fortresses, {bastions} bastions",
                            &[("fortresses", &sum.fortresses.to_string()), ("bastions", &sum.bastions.to_string())],
                        ),
                    ]
                    .join(" | "),
                ];
            }
            vec![::mors::core::lang::tr("Not in a world.").into_owned()]
        }),
        Some("set") => {
            let Some(raw) = args.get(1) else {
                return vec![::mors::core::lang::tr("Use .seed set <seed> [force]").into_owned()];
            };
            let force = args.get(2).is_some_and(|w| w.eq_ignore_ascii_case("force"));
            let reply = runtime::with(|rt| rt.modules.seed.apply_text(raw, force));
            vec![reply.message]
        }
        Some("copy") => {
            if let Some(seed) = runtime::with(|rt| rt.modules.seed.current_seed()) {
                game.clipboard.set(&seed.to_string());
                vec![::mors::core::lang::trf("Copied seed {seed} to clipboard.", &[("seed", &seed.to_string())])]
            } else {
                vec![::mors::core::lang::tr("World seed is not known yet.").into_owned()]
            }
        }
        Some("forget") => {
            let ok = runtime::with(|rt| rt.modules.seed.forget_current());
            vec![
                ::mors::core::lang::tr(if ok { "Forgot seed and clues for this world." } else { "No active world." })
                    .into_owned(),
            ]
        }
        Some("rescan") => {
            let ok = runtime::with(|rt| rt.modules.seed.rescan_current());
            vec![
                ::mors::core::lang::tr(if ok {
                    "Cleared clues and queued a fresh area scan."
                } else {
                    "No active world."
                })
                .into_owned(),
            ]
        }
        Some("gui" | "open") => {
            ask_window();
            Vec::new()
        }
        Some(other) => vec![::mors::core::lang::trf(
            "Unknown .seed subcommand '{cmd}'. Use: {usage}",
            &[("cmd", other), ("usage", ".seed [show|set <seed>|copy|forget|rescan|gui]")],
        )],
    }
}
