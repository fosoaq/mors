// Seed Cracker, the game side: captures singleplayer save seed or server hashed_seed, scans
// End/Overworld/Nether clues, runs the background solver, keeps the worlds in the shared folder's seeds.list
// (one file for every account and window, merged, not overwritten) and a copy in seeds.txt,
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
use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
/// Scans run this often (ticks) and never longer than the budget, nearest chunks first.
const SCAN_EVERY: u32 = 5;
const SCAN_BUDGET: Duration = Duration::from_millis(2);
/// The shared file is looked at this often (ticks); a change of ours is written at once.
const SYNC_EVERY: u32 = 20;

/// What older versions kept for this game folder alone: read once into the shared worlds.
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
/// Stops the search running now (another world, the module off, a newer search).
static CRACK_CANCEL: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);

fn cancel_crack() {
    if let Ok(mut guard) = CRACK_CANCEL.lock()
        && let Some(flag) = guard.take()
    {
        flag.store(true, Ordering::Relaxed);
    }
}

/// Shared cached `VanillaTerrain` instances keyed by `(seed, dim)` for Seed ESP and Stealth Tunnel.
static TERRAIN_CACHE: Mutex<Vec<((i64, String), Arc<VanillaTerrain>)>> = Mutex::new(Vec::new());

thread_local! {
    static IDS: RefCell<(usize, Vec<Kind>)> = const { RefCell::new((0, Vec::new())) };
    static TICKS: RefCell<u32> = const { RefCell::new(0) };
    static WRITTEN_SEEDS: RefCell<Option<String>> = const { RefCell::new(None) };
    static ASKED: RefCell<BTreeSet<i64>> = const { RefCell::new(BTreeSet::new()) };
    /// The shared file as this window last read or wrote it.
    static SHARED_STAMP: Cell<u64> = const { Cell::new(0) };
    static SYNC_TICKS: Cell<u32> = const { Cell::new(0) };
    static SYNC_NOW: Cell<bool> = const { Cell::new(true) };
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
        registry: &game.pack.assets.registry,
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

/// Takes in the worlds of the shared file: what they hold is added to ours, and a world cleared in
/// another window is cleared here too.
fn adopt(s: &mut SeedState, all: std::collections::BTreeMap<i64, seed::World>) -> bool {
    let mut restart = false;
    for (hashed, world) in all {
        let mine = s.worlds.entry(hashed).or_default();
        let (reset, had_seed) = (mine.reset, mine.seed.is_some());
        mine.merge(&world);
        if s.current != Some(hashed) {
            continue;
        }
        if mine.reset != reset {
            s.checked.clear();
            s.eye_lines.clear();
            s.crack = None;
            s.crack_key = 0;
            restart = true;
        }
        if !had_seed && let Some(seed) = mine.seed {
            s.found = Some(seed);
            s.crack = None;
        }
    }
    restart
}

/// Puts what this window knows into the shared worlds (`write`) and takes in what the other windows
/// and accounts found. False when the file is busy: try again soon.
fn sync(game: &Game<'_>, write: bool) -> bool {
    let shared = ::mors::shared();
    if !write && shared.seeds_stamp() == SHARED_STAMP.get() {
        return true;
    }
    let all = if write {
        let mine = runtime::with(|rt| rt.modules.seed.worlds.clone());
        shared.merge_seeds(&mine)
    } else {
        shared.seeds()
    };
    let all = match all {
        Ok(all) => all,
        Err(e) => {
            log::debug!("Seed Cracker: shared worlds not reached: {e}");
            return false;
        }
    };
    SHARED_STAMP.set(shared.seeds_stamp());
    let (restart, copy) = runtime::with(|rt| {
        let restart = adopt(&mut rt.modules.seed, all);
        (restart, SeedsFile::write(&rt.modules.seed.worlds))
    });
    if restart {
        cancel_crack();
    }
    write_seeds_file(game, copy);
    true
}

/// Reads what older versions kept beside the game (this folder's own worlds and seeds) into the
/// state; the first sync puts it in the shared file, where it stays for every account.
fn ensure_loaded(game: &Game<'_>) {
    let needed = runtime::with(|rt| !rt.modules.seed.loaded);
    if !needed {
        return;
    }
    let text = std::fs::read_to_string(data_file(game, SAVE_FILE)).unwrap_or_default();
    let seeds = std::fs::read_to_string(data_file(game, SeedsFile::NAME)).unwrap_or_default();
    runtime::with(|rt| {
        let s = &mut rt.modules.seed;
        if s.loaded {
            return;
        }
        s.load_text(&text);
        for (hashed, seed, source) in SeedsFile::read(&seeds).into_iter().filter(|(h, _, _)| *h != 0) {
            let w = s.worlds.entry(hashed).or_default();
            if w.seed.is_none() && w.reset == 0 {
                w.set_seed(seed, source);
            }
        }
        s.loaded = true;
        s.dirty = true;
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
            let hashed = match &ev {
                CrackDone::Seed { hashed, .. } | CrackDone::NoSeed { hashed } | CrackDone::TooMany { hashed } => {
                    *hashed
                }
            };
            if s.current != Some(hashed) {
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
    flush(game, true);
    close
}

/// Writes a change of ours to the shared worlds (`now`: at once, else at most once a second).
fn flush(game: &Game<'_>, now: bool) {
    thread_local! {
        static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    }
    if !runtime::with(|rt| rt.modules.seed.dirty) {
        return;
    }
    if !now && LAST.get().is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
        return;
    }
    runtime::with(|rt| rt.modules.seed.dirty = false);
    if sync(game, true) {
        LAST.set(Some(Instant::now()));
    } else {
        runtime::with(|rt| rt.modules.seed.dirty = true);
    }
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
        cancel_crack();
        runtime::with(|rt| {
            rt.modules.seed.crack = None;
            rt.modules.seed.crack_key = 0;
        });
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
    // A server that sends a zero hash hides its seed: there is nothing to check a seed against, and every such
    // server would share one entry. Nothing is collected there.
    let (hashed, hidden) = match (save_seed, game.remote.as_ref()) {
        (Some(seed), _) => (Some(horizon_core::biome::obfuscate_seed(seed)), false),
        (None, Some(remote)) if remote.hashed_seed == 0 => (None, true),
        (None, Some(remote)) => (Some(remote.hashed_seed), false),
        _ => (None, false),
    };
    let dim = game.dim.id();

    let changed_world = runtime::with(|rt| {
        let s = &mut rt.modules.seed;
        let changed = s.current != hashed;
        if changed {
            s.checked.clear();
            s.eye_lines.clear();
            s.crack = None;
            s.crack_key = 0;
            s.unchecked = None;
        }
        s.current = hashed;
        s.hidden = hidden;
        s.dim = if dim == OVERWORLD {
            seed::DIM_OVERWORLD
        } else if dim == NETHER {
            seed::DIM_NETHER
        } else if dim == END {
            seed::DIM_END
        } else {
            u8::MAX
        };
        if let (Some(seed), Some(w)) = (save_seed, s.world()) {
            let changed = w.set_seed(seed, Source::Save);
            s.dirty |= changed;
        }
        changed
    });
    if changed_world {
        // Another world: its search is of no use, and the other accounts may know this one already.
        cancel_crack();
        SYNC_NOW.set(true);
    }

    if let Some(h) = hashed {
        from_files(game, h, import_scx);
    }

    let at = [player.position.x, player.position.y, player.position.z];
    if dim == OVERWORLD && hashed.is_some() {
        track_eyes(game);
    }

    let (scan_due, slow_due) = TICKS.with_borrow_mut(|t| {
        *t = t.wrapping_add(1);
        (*t % SCAN_EVERY == 0, *t % 20 == 0)
    });
    if scan_due && hashed.is_some() {
        let deadline = Instant::now() + SCAN_BUDGET;
        if dim == END {
            scan_end(game, at, deadline);
        } else if dim == OVERWORLD {
            scan_temples(game, at, deadline);
            scan_overworld(game, at, deadline);
        } else if dim == NETHER {
            scan_nether(game, at, deadline);
        }
    }
    if slow_due && auto_crack {
        start_crack(hashed);
    }

    if let Some(seed) = runtime::with(|rt| rt.modules.seed.found.take()) {
        game.show_action_bar(Text::literal(format!("World seed found: {seed}")).with_color(0x55FF55));
        game.audio.play("minecraft:entity.player.levelup", None, 0.7, 1.4);
    }

    // Ours goes out when it changes, the others' comes in every second (and when the world changes).
    let looks = SYNC_TICKS.with(|t| {
        t.set(t.get().wrapping_add(1));
        t.get() % SYNC_EVERY == 0
    });
    let seed_known = runtime::with(|rt| rt.modules.seed.current_seed().is_some());
    flush(game, seed_known);
    if SYNC_NOW.get() || looks {
        if sync(game, false) {
            SYNC_NOW.set(false);
        }
    }
}

/// SeedCrackerX's list of seeds it cracked, for a world it has solved already.
fn from_files(game: &Game<'_>, hashed: i64, import_scx: bool) {
    if !import_scx || ASKED.with_borrow(|a| a.contains(&hashed)) {
        return;
    }
    ASKED.with_borrow_mut(|a| a.insert(hashed));
    if runtime::with(|rt| rt.modules.seed.current_seed().is_some()) {
        return;
    }
    let scx = std::fs::read_to_string(game.native_data_dir("seedcrackerx").join("known_seeds.txt")).unwrap_or_default();
    let found = seed::read_seedcrackerx(&scx).into_iter().find(|(h, _)| *h == hashed).map(|(_, seed)| seed);
    let Some(seed) = found else {
        return;
    };
    runtime::with(|rt| {
        if let Some(w) = rt.modules.seed.world()
            && w.seed.is_none()
        {
            w.set_seed(seed, Source::SeedCrackerX);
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

fn scan_end(game: &Game<'_>, at: [f64; 3], deadline: Instant) {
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
    let known = runtime::with(|rt| rt.modules.seed.current_world().map(|w| w.cities.clone()).unwrap_or_default());
    let mut found = Vec::new();
    let mut empty = Vec::new();
    for c in unchecked(at, SCAN_CITY, |c| crack::END_CITIES.possible(c)) {
        if known.contains(&c) {
            continue;
        }
        match seed::city_starts_in(c, kind) {
            Some(true) => found.push(c),
            Some(false) => empty.push(c),
            None => {}
        }
        if Instant::now() > deadline {
            break;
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

fn scan_temples(game: &Game<'_>, at: [f64; 3], deadline: Instant) {
    if runtime::with(|rt| rt.modules.seed.current_seed().is_some()) {
        return;
    }
    let kinds = kinds(game);
    let kind = |x, y, z| block_kind(game, &kinds, x, y, z);
    let known: BTreeSet<[i32; 2]> = runtime::with(|rt| {
        rt.modules.seed.current_world().map(|w| w.temples.iter().map(|t| t.1).collect()).unwrap_or_default()
    });
    let (mut found, mut empty) = (Vec::new(), Vec::new());
    for c in unchecked(at, SCAN_TEMPLE, |c| crack::DESERT_PYRAMIDS.possible(c) || crack::MONUMENTS.possible(c)) {
        if known.contains(&c) {
            continue;
        }
        match seed::temple_in(c, kind) {
            Some(Some(t)) => found.push((t.code(), c)),
            Some(None) => empty.push(c),
            None => {}
        }
        if Instant::now() > deadline {
            break;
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
    let mut out: Vec<[i32; 2]> = runtime::with(|rt| {
        let checked = &rt.modules.seed.checked;
        (-16..=16)
            .flat_map(|dx| (-16..=16).map(move |dz| [pcx + dx, pcz + dz]))
            .filter(|&c| possible(c) && !checked.contains(&(what, c)))
            .collect()
    });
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

fn scan_overworld(game: &Game<'_>, at: [f64; 3], deadline: Instant) {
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
        if Instant::now() > deadline {
            break;
        }
    }
    let (mut crying, mut rooms) = (Vec::new(), Vec::new());
    let mut budget = SECTIONS_PER_PASS;
    for c in unchecked(at, SCAN_OVERWORLD_BLOCKS, |_| true) {
        if !loaded(game, c) {
            continue;
        }
        if Instant::now() > deadline {
            break;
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

fn scan_nether(game: &Game<'_>, at: [f64; 3], deadline: Instant) {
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
        if Instant::now() > deadline {
            break;
        }
    }
    let (mut crying, mut bastions) = (Vec::new(), Vec::new());
    let mut budget = SECTIONS_PER_PASS;
    for c in unchecked(at, SCAN_NETHER_BLOCKS, |_| true) {
        if !loaded(game, c) {
            continue;
        }
        if Instant::now() > deadline {
            break;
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
    let cancel = Arc::new(AtomicBool::new(false));
    if let Ok(mut guard) = CRACK_CANCEL.lock()
        && let Some(old) = guard.replace(cancel.clone())
    {
        old.store(true, Ordering::Relaxed);
    }
    let spawned = std::thread::Builder::new().name("mors-seed-crack".into()).spawn(move || {
        // Half the cores at most, and at a low priority: the game keeps its frames while this runs.
        let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 4));
        let progress = |part: f32| {
            if let Ok(mut guard) = CRACK_PROGRESS.lock() {
                *guard = Some((hashed, part));
            }
        };
        let outcome = crack::crack(&pillars, &clues, hashed, &crack::Obfuscated, threads, &progress, &cancel);
        let done = match outcome {
            crack::Outcome::Seed(seed) => CrackDone::Seed { hashed, seed },
            crack::Outcome::NoSeed => CrackDone::NoSeed { hashed },
            crack::Outcome::TooMany => CrackDone::TooMany { hashed },
            // Stopped from outside: whoever stopped it has already reset the status.
            crack::Outcome::Cancelled => return,
        };
        if let Ok(mut guard) = CRACK_DONE.lock() {
            *guard = Some(done);
        }
    });
    if spawned.is_err() {
        runtime::with(|rt| {
            rt.modules.seed.crack = None;
            rt.modules.seed.crack_key = 0;
        });
    }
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
            if s.hidden {
                let a = seed::advise(s);
                return vec![a.headline, a.next];
            }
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
                    seed::advise(s).next,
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
