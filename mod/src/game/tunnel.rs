//! Stealth Tunnel, the game side: digs a 2x1 or 1x1 crawl tunnel toward a Waypoint,
//! coordinates, or straight ahead, and backfills behind using the world seed (`VanillaTerrain`),
//! falling back to pre-dug block snapshots or configured blocks. Handles Silk Touch pickaxes,
//! durability protection, and Mending auto-repair via XP bottles or offhand swap + XP ores.
//! Added as `crate::game::remote::mors_tunnel`.

use std::collections::{BTreeSet, HashSet};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex, OnceLock,
};

use crate::game::remote::{mors_build, mors_dig, mors_seed};
use crate::game::{Game, Screen};
use ::mors::core::modules::stealth_tunnel::{
    self as st, cardinal_from_yaw, evaluate_tools, fallback_item_id, is_restorable_block,
    is_xp_ore, matching_items_for, normalize_drop_to_block, resolve_waypoint, step_plan,
    yaw_for_dir, PickCandidate, TargetMode, ToolAction, TunnelAct, TunnelSize, WaypointOption,
    WaypointPicker,
};
use ::mors::core::modules::waypoints;
use ::mors::core::{runtime, NoticeKind};
use horizon_client::chunk::Chunk;
use horizon_client::menu::Input;
use horizon_client::pose::Pose;
use horizon_client::streaming::{ChunkGenerator as _, Proto};
use horizon_protocol::packets::play::{self, Serverbound as S};

const OVERWORLD: &str = "minecraft:overworld";
const NETHER: &str = "minecraft:the_nether";
const END: &str = "minecraft:the_end";
const MAX_CACHED_SEED_CHUNKS: usize = 16;
const MAX_INFLIGHT_SEED_CHUNKS: usize = 2;
const BACKFILL_REACH: f64 = 5.0;
const DIG_REACH_SQ: f64 = 20.25; // 4.5^2

static PICKER_ASK: AtomicBool = AtomicBool::new(false);

pub(in crate::game) fn ask_window() {
    PICKER_ASK.store(true, Ordering::Relaxed);
}

pub(in crate::game) fn take_window_ask() -> bool {
    PICKER_ASK.swap(false, Ordering::Relaxed)
}

pub(in crate::game) fn dim_id(game: &Game<'_>) -> &'static str {
    match game.dim.id() {
        "minecraft:the_nether" => NETHER,
        "minecraft:the_end" => END,
        _ => OVERWORLD,
    }
}

fn short_dim(dim: &str) -> String {
    match dim {
        OVERWORLD => "Overworld".into(),
        NETHER => "Nether".into(),
        END => "The End".into(),
        other => other.strip_prefix("minecraft:").unwrap_or(other).to_owned(),
    }
}

// -----------------------------------------------------------------------------
// Async World-Seed Chunk Cache (VanillaTerrain)
// -----------------------------------------------------------------------------

type ChunkKey = (String, i64, i32, i32);

#[derive(Default)]
struct SeedChunkCache {
    chunks: Vec<(ChunkKey, Arc<Chunk>)>,
    inflight: HashSet<ChunkKey>,
}

static SEED_CHUNKS: OnceLock<Mutex<SeedChunkCache>> = OnceLock::new();

fn cache_lock() -> &'static Mutex<SeedChunkCache> {
    SEED_CHUNKS.get_or_init(|| Mutex::new(SeedChunkCache::default()))
}

fn seed_chunk_lookup(dim: &str, seed: i64, cx: i32, cz: i32) -> Option<Arc<Chunk>> {
    let mut cache = cache_lock().lock().unwrap_or_else(|e| e.into_inner());
    let pos = cache.chunks.iter().position(|(k, _)| k.0 == dim && k.1 == seed && k.2 == cx && k.3 == cz)?;
    let entry = cache.chunks.remove(pos);
    let out = entry.1.clone();
    cache.chunks.push(entry);
    Some(out)
}

fn ensure_seed_chunk(game: &Game<'_>, seed: i64, dim: &str, cx: i32, cz: i32) {
    let key = (dim.to_owned(), seed, cx, cz);
    {
        let mut cache = cache_lock().lock().unwrap_or_else(|e| e.into_inner());
        if cache.chunks.iter().any(|(k, _)| *k == key)
            || cache.inflight.contains(&key)
            || cache.inflight.len() >= MAX_INFLIGHT_SEED_CHUNKS
        {
            return;
        }
        cache.inflight.insert(key.clone());
    }
    let Some(t) = mors_seed::terrain(game, seed, dim) else {
        cache_lock().lock().unwrap_or_else(|e| e.into_inner()).inflight.remove(&key);
        return;
    };
    std::thread::spawn(move || {
        let mut worker = t.worker();
        worker.set_structures_only(false);
        let around = |x: i32, z: i32, i: usize| (x + i as i32 % 3 - 1, z + i as i32 / 3 - 1);
        let mut region: [Proto; 9] = std::array::from_fn(|i| {
            let (px, pz) = around(cx, cz, i);
            t.proto(&mut worker, px, pz)
        });
        t.decorate(&mut worker, &mut region);
        let [_, _, _, _, middle, ..] = region;
        let finished = Arc::new(t.finish(middle));
        let mut cache = cache_lock().lock().unwrap_or_else(|e| e.into_inner());
        cache.inflight.remove(&key);
        if cache.chunks.len() >= MAX_CACHED_SEED_CHUNKS {
            cache.chunks.remove(0);
        }
        cache.chunks.push((key, finished));
    });
}

fn seed_block_at(game: &Game<'_>, seed: i64, dim: &str, pos: [i32; 3]) -> Option<String> {
    let (cx, cz) = (pos[0] >> 4, pos[2] >> 4);
    let Some(chunk) = seed_chunk_lookup(dim, seed, cx, cz) else {
        ensure_seed_chunk(game, seed, dim, cx, cz);
        return None;
    };
    let sid = horizon_world::registry::BlockStateId(chunk.get(pos[0] & 15, pos[1], pos[2] & 15));
    game.pack.assets.registry.state(sid).map(|s| s.name.clone())
}

// -----------------------------------------------------------------------------
// Waypoint Picker GUI Integration
// -----------------------------------------------------------------------------

pub(in crate::game) fn build_picker(game: &Game<'_>) -> WaypointPicker {
    let dim = dim_id(game);
    let feet = mors_build::feet(game);
    let here = [f64::from(feet[0]) + 0.5, f64::from(feet[1]), f64::from(feet[2]) + 0.5];
    runtime::with(|rt| {
        let current = rt.registry.text(st::ID, "waypoint").to_owned();
        let entries = rt
            .modules
            .waypoints
            .book
            .points
            .iter()
            .filter_map(|w| {
                let p = waypoints::placed(w, dim, true)?;
                let scaled = [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32];
                let dx = p[0] - here[0];
                let dy = p[1] - here[1];
                let dz = p[2] - here[2];
                let dist_m = (dx * dx + dy * dy + dz * dz).sqrt();
                Some(WaypointOption {
                    name: w.name.clone(),
                    dim_label: short_dim(&w.dim),
                    raw_pos: w.pos,
                    scaled_pos: scaled,
                    dist_m,
                    same_dim: w.dim == dim,
                })
            })
            .collect();
        WaypointPicker::new(entries, current)
    })
}

pub(in crate::game) fn apply_acts(_game: &mut Game<'_>, acts: Vec<TunnelAct>) -> bool {
    let mut close = false;
    for act in acts {
        match act {
            TunnelAct::Close => close = true,
            TunnelAct::Select(name) => {
                runtime::with(|rt| {
                    let _ = rt.registry.set(st::ID, "target_mode", ::mors::core::setting::Value::Choice(0));
                    let _ = rt.registry.set(st::ID, "waypoint", ::mors::core::setting::Value::Text(name.clone()));
                    rt.registry.notify(NoticeKind::Info, format!("Stealth Tunnel target -> {name}"));
                });
                close = true;
            }
        }
    }
    close
}

// -----------------------------------------------------------------------------
// Inventory, Block & Pickaxe Helpers
// -----------------------------------------------------------------------------

fn own_menu_ready(game: &Game<'_>) -> bool {
    game.container.is_none()
        && game.station.is_none()
        && game.carried.is_none()
        && matches!(game.screen, Screen::Playing | Screen::Inventory)
}

fn world_block_name(game: &Game<'_>, pos: [i32; 3]) -> Option<String> {
    let sid = game.world.block(pos[0], pos[1], pos[2]);
    game.pack.assets.registry.state(sid).map(|s| s.name.clone())
}

fn is_liquid(game: &Game<'_>, pos: [i32; 3]) -> bool {
    world_block_name(game, pos).is_some_and(|n| {
        matches!(n.as_str(), "minecraft:lava" | "minecraft:water" | "minecraft:flowing_lava" | "minecraft:flowing_water")
    })
}

fn pick_candidates(game: &Game<'_>) -> Vec<PickCandidate> {
    let items = game.items();
    let mut out = Vec::new();
    for slot in 0..36usize {
        let Some(stack) = game.stack_in(slot) else { continue };
        let short = stack.item.strip_prefix("minecraft:").unwrap_or(&stack.item);
        if !short.ends_with("_pickaxe") {
            continue;
        }
        let max = horizon_items::durability::stack_max_damage(items, stack);
        let durability = if game.creative || max == 0 {
            u32::MAX
        } else {
            max.saturating_sub(stack.damage)
        };
        out.push(PickCandidate {
            slot,
            durability,
            max_durability: max,
            silk_touch: stack.enchantment_level("minecraft:silk_touch") > 0,
            mending: stack.enchantment_level("minecraft:mending") > 0,
            efficiency: stack.enchantment_level("minecraft:efficiency"),
        });
    }
    out
}

fn hotbar_destination(game: &Game<'_>) -> usize {
    for i in 0..9 {
        if game.stack_in(i).is_none() {
            return i;
        }
    }
    for i in (0..9).rev() {
        let is_pick = game.stack_in(i).is_some_and(|s| s.item.ends_with("_pickaxe"));
        if !is_pick {
            return i;
        }
    }
    8
}

/// Ensures `slot` (`0..36`) is in the hotbar and selected (`game.selected`).
fn bring_and_select(game: &mut Game<'_>, slot: usize) -> bool {
    if slot < 9 {
        if game.selected != slot {
            game.selected = slot;
            game.remote_send_carried();
        }
        return true;
    }
    if !own_menu_ready(game) {
        return false;
    }
    let hb = hotbar_destination(game);
    let ok = game.tweak_click(slot, 0, Input::Pickup) && game.tweak_click(hb, 0, Input::Pickup);
    if game.carried.is_some() {
        game.tweak_click(slot, 0, Input::Pickup);
    }
    if ok {
        game.selected = hb;
        game.remote_send_carried();
    }
    ok
}

fn find_block_slot(game: &mut Game<'_>, expected: &str, fallback_choice: &str) -> Option<usize> {
    let want_norm = normalize_drop_to_block(expected);
    let mut try_names = vec![want_norm];
    for alt in matching_items_for(expected) {
        if !try_names.iter().any(|s| s == alt) {
            try_names.push(alt.to_owned());
        }
    }
    if let Some(fb) = fallback_item_id(fallback_choice)
        && !try_names.iter().any(|s| s == fb)
    {
        try_names.push(fb.to_owned());
    }

    // 1) Hotbar exact / alias / configured fallback
    for target in &try_names {
        if let Some(slot) = mors_build::block_slot(game, |item| item == target && mors_build::full_block(game, item)) {
            return Some(slot);
        }
    }
    // 2) Main inventory (9..36) exact / alias / fallback -> pull into hotbar
    if own_menu_ready(game) {
        for target in &try_names {
            if let Some(inv_slot) = (9..36).find(|&i| {
                game.stack_in(i).is_some_and(|s| s.item.as_ref() == target && mors_build::full_block(game, &s.item))
            }) {
                let hb = hotbar_destination(game);
                let ok = game.tweak_click(inv_slot, 0, Input::Pickup) && game.tweak_click(hb, 0, Input::Pickup);
                if game.carried.is_some() {
                    game.tweak_click(inv_slot, 0, Input::Pickup);
                }
                if ok {
                    return Some(hb);
                }
            }
        }
    }
    // 3) "any" fallback or last-resort any solid building block in hotbar (never tools/beds/tnt)
    if fallback_choice == "any" {
        return mors_build::block_slot(game, |item| mors_build::full_block(game, item));
    }
    None
}

fn stop_baritone(game: &mut Game<'_>) {
    let had = runtime::with(|rt| rt.modules.stealth_tunnel.baritone_goal.take().is_some());
    if had {
        crate::game::mors_miner::baritone_cmd(game, "b stop");
    }
}

// -----------------------------------------------------------------------------
// Auto-Repair Helpers (XP Bottles & Strict XP-Ore Mining with Offhand Swap)
// -----------------------------------------------------------------------------

fn restore_offhand_pickaxe(game: &mut Game<'_>) {
    let origin = runtime::with(|rt| rt.modules.stealth_tunnel.repair_origin_slot);
    let off_is_pick = game.offhand.as_ref().is_some_and(|s| s.item.ends_with("_pickaxe"));
    if !off_is_pick {
        runtime::with(|rt| rt.modules.stealth_tunnel.repair_origin_slot = None);
        return;
    }
    if !own_menu_ready(game) {
        return;
    }
    let dst = origin.filter(|&i| i < 36).unwrap_or_else(|| hotbar_destination(game));
    if game.tweak_click(dst, 40, Input::Swap) {
        runtime::with(|rt| rt.modules.stealth_tunnel.repair_origin_slot = None);
    }
}

fn find_nearest_xp_ore(game: &Game<'_>, eye: [f64; 3], feet: [i32; 3]) -> Option<[i32; 3]> {
    let mut best: Option<(f64, [i32; 3])> = None;
    for dx in -5..=5 {
        for dy in -3..=4 {
            for dz in -5..=5 {
                let pos = [feet[0] + dx, feet[1] + dy, feet[2] + dz];
                let d2 = (f64::from(pos[0]) + 0.5 - eye[0]).powi(2)
                    + (f64::from(pos[1]) + 0.5 - eye[1]).powi(2)
                    + (f64::from(pos[2]) + 0.5 - eye[2]).powi(2);
                if d2 > DIG_REACH_SQ {
                    continue;
                }
                if let Some(name) = world_block_name(game, pos)
                    && is_xp_ore(&name)
                {
                    if best.is_none_or(|(bd, _)| d2 < bd) {
                        best = Some((d2, pos));
                    }
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

fn handle_repair(game: &mut Game<'_>, s: &st::Settings, damaged_slot: usize) {
    stop_baritone(game);
    runtime::with(|rt| {
        rt.modules.stealth_tunnel.walk = false;
        rt.modules.stealth_tunnel.jump = false;
        rt.modules.stealth_tunnel.sneak = false;
    });

    // Ensure the damaged Mending pickaxe is in offhand so it absorbs XP orbs cleanly,
    // especially when mining XP ores with a different non-Silk-Touch pickaxe.
    let off_needs_mend = game.offhand.as_ref().is_some_and(|st| {
        if st.enchantment_level("minecraft:mending") == 0 {
            return false;
        }
        let max = horizon_items::durability::stack_max_damage(game.items(), st);
        max > 0 && max.saturating_sub(st.damage) < s.repair_to
    });

    if !off_needs_mend {
        if !own_menu_ready(game) {
            return;
        }
        if game.tweak_click(damaged_slot, 40, Input::Swap) {
            runtime::with(|rt| rt.modules.stealth_tunnel.repair_origin_slot = Some(damaged_slot));
        }
        return;
    }

    // 1) Prefer XP bottles if enabled and present in hotbar/inventory
    if s.use_xp_bottles {
        let bottle_slot = (0..9).find(|&i| game.stack_in(i).is_some_and(|st| st.item.as_ref() == "minecraft:experience_bottle"))
            .or_else(|| {
                if !own_menu_ready(game) {
                    return None;
                }
                let inv = (9..36).find(|&i| game.stack_in(i).is_some_and(|st| st.item.as_ref() == "minecraft:experience_bottle"))?;
                let hb = hotbar_destination(game);
                let ok = game.tweak_click(inv, 0, Input::Pickup) && game.tweak_click(hb, 0, Input::Pickup);
                if game.carried.is_some() {
                    game.tweak_click(inv, 0, Input::Pickup);
                }
                ok.then_some(hb)
            });

        if let Some(slot) = bottle_slot {
            let wait = runtime::with(|rt| {
                let w = &mut rt.modules.stealth_tunnel.xp_throw_cooldown;
                *w = w.saturating_sub(1);
                *w
            });
            if wait == 0 && bring_and_select(game, slot) {
                let seq = game.next_sequence();
                game.send(S::UseItem(play::UseItem {
                    hand: 0,
                    sequence: seq,
                    yaw: game.yaw,
                    pitch: 90.0,
                }));
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.xp_throw_cooldown = 2;
                    rt.modules.stealth_tunnel.status = "Repairing pickaxe with XP bottles".into();
                });
            }
            return;
        }
    }

    // 2) Otherwise look for nearby XP-dropping ores (coal, diamond, emerald, lapis, redstone, quartz, nether_gold, sculk)
    // and NEVER mine them with a Silk Touch pickaxe!
    let Some(eye) = game.eye_position() else { return };
    let feet = mors_build::feet(game);
    let Some(ore_pos) = find_nearest_xp_ore(game, eye, feet) else {
        runtime::with(|rt| {
            rt.modules.stealth_tunnel.status = "Repair needed: no XP bottles or nearby XP ores".into();
        });
        return;
    };

    let non_silk = pick_candidates(game)
        .into_iter()
        .filter(|p| !p.silk_touch && p.durability > s.min_durability)
        .max_by_key(|p| (p.efficiency, p.durability));
    let Some(non_silk) = non_silk else {
        runtime::with(|rt| {
            rt.modules.stealth_tunnel.status = "Repair paused: need non-Silk-Touch pickaxe to mine XP ores".into();
        });
        return;
    };

    if bring_and_select(game, non_silk.slot) {
        let mut done = runtime::with(|rt| rt.modules.stealth_tunnel.dig_progress.take());
        let _ = mors_dig::work(game, ore_pos, &mut done);
        runtime::with(|rt| {
            rt.modules.stealth_tunnel.dig_progress = done;
            rt.modules.stealth_tunnel.status = format!(
                "Mending pickaxe via XP ore at {} {} {}",
                ore_pos[0], ore_pos[1], ore_pos[2]
            );
        });
    }
}

// -----------------------------------------------------------------------------
// Main Tick
// -----------------------------------------------------------------------------

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    // Handle ClickGUI "Browse waypoints..." button press immediately even before playing checks.
    if runtime::with(|rt| {
        if rt.registry.bool(st::ID, "browse_waypoints") {
            let _ = rt.registry.set(st::ID, "browse_waypoints", ::mors::core::setting::Value::Bool(false));
            true
        } else {
            false
        }
    }) {
        ask_window();
    }

    let enabled = runtime::with(|rt| rt.registry.is_on(st::ID));
    if !enabled || !game.playing() || game.player.is_none() || game.title.is_some() {
        stop_baritone(game);
        if !enabled {
            restore_offhand_pickaxe(game);
            runtime::with(|rt| rt.modules.stealth_tunnel.reset_all());
        } else {
            runtime::with(|rt| rt.modules.stealth_tunnel.reset_motion());
        }
        return;
    }

    let settings = runtime::with(|rt| st::Settings::from(&rt.registry));
    let feet = mors_build::feet(game);
    let Some(eye) = game.eye_position() else { return };
    let player_pos = game.player.as_ref().map(|p| [p.position.x, p.position.y, p.position.z]).unwrap_or([0.0; 3]);
    let dim = dim_id(game);
    let seed = mors_seed::current_seed();

    // Prefetch current and adjacent world-seed chunks ahead if use_seed is on.
    if settings.use_seed
        && let Some(wseed) = seed
    {
        let dir = runtime::with(|rt| {
            rt.modules.stealth_tunnel.straight_dir.unwrap_or_else(|| cardinal_from_yaw(game.yaw))
        });
        let cx = feet[0] >> 4;
        let cz = feet[2] >> 4;
        ensure_seed_chunk(game, wseed, dim, cx, cz);
        let ahead = [feet[0] + dir[0] * 16, feet[2] + dir[2] * 16];
        ensure_seed_chunk(game, wseed, dim, ahead[0] >> 4, ahead[1] >> 4);
    }

    // Track nearby solid blocks & enqueue anything newly dug (covers both Baritone & standalone digs).
    let tick_now = runtime::with(|rt| {
        rt.modules.stealth_tunnel.tick_counter += 1;
        rt.modules.stealth_tunnel.tick_counter
    });
    let mut newly_dug: Vec<([i32; 3], String, bool)> = Vec::new();
    let mut currently_solid: Vec<([i32; 3], String)> = Vec::new();
    for dx in -3..=3 {
        for dy in -1..=2 {
            for dz in -3..=3 {
                let p = [feet[0] + dx, feet[1] + dy, feet[2] + dz];
                if let Some(name) = world_block_name(game, p) {
                    if is_restorable_block(&name) && !mors_build::open(game, p) {
                        currently_solid.push((p, name));
                    }
                }
            }
        }
    }
    runtime::with(|rt| {
        let s = &mut rt.modules.stealth_tunnel;
        let solid_set: BTreeSet<[i32; 3]> = currently_solid.iter().map(|(p, _)| *p).collect();
        let prev_keys: Vec<[i32; 3]> = s.seen_solids.keys().copied().collect();
        for p in prev_keys {
            if !solid_set.contains(&p)
                && dist_sq(eye, p) <= 25.0
                && let Some(prev_name) = s.seen_solids.remove(&p)
            {
                newly_dug.push((p, prev_name, false));
            }
        }
        for (p, name) in currently_solid {
            s.seen_solids.entry(p).or_insert(name);
        }
    });
    for (p, prev_name, _) in newly_dug {
        let (expected, seeded) = if settings.use_seed
            && let Some(wseed) = seed
            && let Some(seed_name) = seed_block_at(game, wseed, dim, p)
            && is_restorable_block(&seed_name)
        {
            (seed_name, true)
        } else {
            (prev_name, false)
        };
        runtime::with(|rt| {
            rt.modules.stealth_tunnel.backfill.record(p, expected, tick_now, seeded);
        });
    }

    // Also upgrade any unseeded queued entries once async VanillaTerrain chunk finishes.
    if settings.use_seed
        && let Some(wseed) = seed
    {
        let need_upgrade: Vec<[i32; 3]> = runtime::with(|rt| {
            rt.modules
                .stealth_tunnel
                .backfill
                .entries
                .iter()
                .filter(|e| !e.seeded)
                .map(|e| e.pos)
                .collect()
        });
        for p in need_upgrade {
            if let Some(seed_name) = seed_block_at(game, wseed, dim, p)
                && is_restorable_block(&seed_name)
            {
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.backfill.record(p, seed_name, tick_now, true);
                });
            }
        }
    }

    // Check if an offhand-repaired pickaxe already crossed repair_to so we restore it before evaluating tools.
    if let Some(off) = game.offhand.as_ref()
        && off.item.ends_with("_pickaxe")
    {
        let max = horizon_items::durability::stack_max_damage(game.items(), off);
        let dur = if game.creative || max == 0 { u32::MAX } else { max.saturating_sub(off.damage) };
        if dur >= settings.repair_to {
            restore_offhand_pickaxe(game);
            runtime::with(|rt| rt.modules.stealth_tunnel.repairing = false);
            return;
        }
    }

    // Backfill pass: restore cleared cells behind the player within reach!
    runtime::with(|rt| rt.modules.stealth_tunnel.backfill.prune_far(eye, 10.0));
    let candidates: Vec<([i32; 3], String)> = runtime::with(|rt| {
        rt.modules
            .stealth_tunnel
            .backfill
            .candidates(player_pos, eye, settings.size, BACKFILL_REACH)
            .into_iter()
            .map(|(p, s)| (p, s.to_owned()))
            .collect()
    });
    let mut placed_count = 0usize;
    for (p, expected) in candidates {
        if placed_count >= settings.per_tick {
            break;
        }
        if !mors_build::open(game, p) {
            runtime::with(|rt| rt.modules.stealth_tunnel.backfill.remove_at(p));
            continue;
        }
        let Some(slot) = find_block_slot(game, &expected, &settings.fallback_block) else {
            continue;
        };
        if !bring_and_select(game, slot) {
            continue;
        }
        if mors_build::place(game, p, false, true, true) {
            placed_count += 1;
            runtime::with(|rt| rt.modules.stealth_tunnel.backfill.remove_at(p));
        }
    }

    // Resolve target goal.
    let target: Option<[i32; 3]> = match settings.target_mode {
        TargetMode::Waypoint => {
            let wp = runtime::with(|rt| resolve_waypoint(&rt.modules.waypoints.book, &settings.waypoint, dim));
            if wp.is_none() {
                stop_baritone(game);
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.reset_motion();
                    rt.modules.stealth_tunnel.status = if settings.waypoint.is_empty() {
                        "Pick a waypoint in Settings or .tunnel wp".into()
                    } else {
                        format!("Waypoint '{}' unavailable in {}", settings.waypoint, short_dim(dim))
                    };
                });
                return;
            }
            wp
        }
        TargetMode::Coords => Some(settings.target_coords),
        TargetMode::Straight => None,
    };

    if let Some(goal) = target {
        let d = (f64::from(goal[0] - feet[0]).powi(2)
            + f64::from(goal[1] - feet[1]).powi(2)
            + f64::from(goal[2] - feet[2]).powi(2))
        .sqrt();
        if d <= 1.5 {
            stop_baritone(game);
            let pending = runtime::with(|rt| rt.modules.stealth_tunnel.backfill.entries.len());
            runtime::with(|rt| {
                rt.modules.stealth_tunnel.walk = false;
                rt.modules.stealth_tunnel.jump = false;
                rt.modules.stealth_tunnel.sneak = false;
                rt.modules.stealth_tunnel.status = format!("Reached target ({pending} blocks left to backfill)");
                if pending == 0 {
                    if let Some(idx) = rt.registry.index(st::ID) {
                        rt.registry.set_on(idx, false);
                    }
                    rt.registry.notify(NoticeKind::Info, "Stealth Tunnel reached target.");
                }
            });
            return;
        }
    }

    // Tool protection & Mending auto-repair check.
    let was_repairing = runtime::with(|rt| rt.modules.stealth_tunnel.repairing);
    let picks = pick_candidates(game);
    // If damaged Mending pickaxe is currently in offhand, evaluate repair against offhand directly!
    if was_repairing
        && let Some(off) = game.offhand.as_ref()
        && off.item.ends_with("_pickaxe")
        && off.enchantment_level("minecraft:mending") > 0
    {
        let max = horizon_items::durability::stack_max_damage(game.items(), off);
        let dur = if game.creative || max == 0 { u32::MAX } else { max.saturating_sub(off.damage) };
        if dur < settings.repair_to {
            handle_repair(game, &settings, 0);
            return;
        }
    }

    let action = evaluate_tools(
        &picks,
        settings.silk_touch,
        settings.min_durability,
        settings.auto_repair,
        settings.repair_below,
        settings.repair_to,
        was_repairing,
    );

    let tool_slot = match action {
        ToolAction::StartRepair { damaged_slot } | ToolAction::ContinueRepair { damaged_slot } => {
            runtime::with(|rt| {
                rt.modules.stealth_tunnel.repairing = true;
                if !rt.modules.stealth_tunnel.repair_notified {
                    rt.modules.stealth_tunnel.repair_notified = true;
                    rt.registry.notify(NoticeKind::Warn, "Stealth Tunnel: repairing Mending pickaxe");
                }
            });
            handle_repair(game, &settings, damaged_slot);
            return;
        }
        ToolAction::StopLowDurability => {
            stop_baritone(game);
            runtime::with(|rt| {
                rt.modules.stealth_tunnel.reset_motion();
                rt.modules.stealth_tunnel.status = "Paused: no safe pickaxe above Min durability".into();
                if !rt.modules.stealth_tunnel.stop_notified {
                    rt.modules.stealth_tunnel.stop_notified = true;
                    rt.registry.notify(NoticeKind::Warn, "Stealth Tunnel paused: low pickaxe durability");
                }
            });
            return;
        }
        ToolAction::UseTool { slot } => {
            restore_offhand_pickaxe(game);
            runtime::with(|rt| {
                rt.modules.stealth_tunnel.repairing = false;
                rt.modules.stealth_tunnel.repair_notified = false;
                rt.modules.stealth_tunnel.stop_notified = false;
            });
            slot
        }
    };

    // 2x1 + Baritone pathing mode (only when Baritone is installed & a target exists; backfill keeps running above).
    if settings.size == TunnelSize::TwoByOne
        && settings.use_baritone
        && crate::game::mors_miner::baritone_installed(game)
        && let Some(goal) = target
    {
        runtime::with(|rt| {
            rt.modules.stealth_tunnel.walk = false;
            rt.modules.stealth_tunnel.jump = false;
            rt.modules.stealth_tunnel.sneak = false;
            rt.modules.stealth_tunnel.status = format!("Baritone -> {} {} {}", goal[0], goal[1], goal[2]);
        });
        let send_new = runtime::with(|rt| rt.modules.stealth_tunnel.baritone_goal != Some(goal));
        if send_new {
            let _ = bring_and_select(game, tool_slot);
            crate::game::mors_miner::baritone_cmd(
                game,
                &format!("b goto {} {} {}", goal[0], goal[1], goal[2]),
            );
            runtime::with(|rt| rt.modules.stealth_tunnel.baritone_goal = Some(goal));
        }
        return;
    }

    stop_baritone(game);

    // 1x1 Crawl pose check & trapdoor initiation if needed.
    let straight_dir = runtime::with(|rt| {
        *rt.modules
            .stealth_tunnel
            .straight_dir
            .get_or_insert_with(|| cardinal_from_yaw(game.yaw))
    });
    let plan = step_plan(feet, target, straight_dir, settings.size);

    if settings.size == TunnelSize::OneByOne {
        let is_crawling = game.player.as_ref().is_some_and(|p| p.pose == Pose::Swimming);
        if !is_crawling {
            let head = [feet[0], feet[1] + 1, feet[2]];
            // If a trapdoor was placed at head height or ceiling is open, help trigger crawl.
            if let Some(name) = world_block_name(game, head)
                && name.ends_with("_trapdoor")
            {
                let seq = game.next_sequence();
                game.send(S::UseItemOn(play::UseItemOn {
                    hand: 0,
                    pos: head,
                    face: 0,
                    cursor: [0.5, 0.5, 0.5],
                    inside: false,
                    world_border: false,
                    sequence: seq,
                }));
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.crawl_trapdoor = Some(head);
                    rt.modules.stealth_tunnel.walk = false;
                    rt.modules.stealth_tunnel.status = "Entering 1x1 crawl pose...".into();
                });
                return;
            }
            if let Some(trap_slot) = (0..36).find(|&i| game.stack_in(i).is_some_and(|st| st.item.ends_with("_trapdoor"))) {
                if bring_and_select(game, trap_slot) {
                    let _ = mors_build::place(game, head, false, true, true);
                    runtime::with(|rt| {
                        rt.modules.stealth_tunnel.crawl_trapdoor = Some(head);
                        rt.modules.stealth_tunnel.walk = false;
                        rt.modules.stealth_tunnel.status = "Placing trapdoor for 1x1 crawl...".into();
                    });
                }
                return;
            }
            runtime::with(|rt| {
                rt.modules.stealth_tunnel.walk = false;
                rt.modules.stealth_tunnel.status = "1x1 waiting: crawl under a block or carry any trapdoor".into();
            });
            return;
        } else if let Some(td) = runtime::with(|rt| rt.modules.stealth_tunnel.crawl_trapdoor)
            && td != [feet[0], feet[1] + 1, feet[2]]
            && world_block_name(game, td).is_some_and(|n| n.ends_with("_trapdoor"))
        {
            // Clean up trapdoor once we crawled out from under it.
            let mut done = runtime::with(|rt| rt.modules.stealth_tunnel.dig_progress.take());
            let _ = mors_dig::work(game, td, &mut done);
            runtime::with(|rt| rt.modules.stealth_tunnel.dig_progress = done);
            return;
        }
    }

    // Steer player yaw smoothly toward the next cardinal column.
    let dx = plan.next_feet[0] - feet[0];
    let dz = plan.next_feet[2] - feet[2];
    if dx != 0 || dz != 0 {
        game.yaw = yaw_for_dir(dx, dz);
    }

    // 1) Seal exposed liquids around the tunnel front before stepping in.
    if settings.plug_liquids {
        for &lp in &plan.liquid_checks {
            if is_liquid(game, lp)
                && dist_sq(eye, lp) <= 22.0
                && let Some(slot) = find_block_slot(game, &settings.fallback_block, &settings.fallback_block)
                && bring_and_select(game, slot)
            {
                let _ = mors_build::place(game, lp, true, true, true);
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.walk = false;
                    rt.modules.stealth_tunnel.status = "Sealing liquid pocket".into();
                });
                return;
            }
        }
    }

    // 2) Record expected seed/natural block & dig any blocking cells in `plan.dig`.
    for &dp in &plan.dig {
        if !mors_build::open(game, dp) {
            if !bring_and_select(game, tool_slot) {
                return;
            }
            if let Some(current_name) = world_block_name(game, dp)
                && is_restorable_block(&current_name)
            {
                let (expected, seeded) = if settings.use_seed
                    && let Some(wseed) = seed
                    && let Some(seed_name) = seed_block_at(game, wseed, dim, dp)
                    && is_restorable_block(&seed_name)
                {
                    (seed_name, true)
                } else {
                    (current_name, false)
                };
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.backfill.record(dp, expected, tick_now, seeded);
                });
            }
            let mut done = runtime::with(|rt| rt.modules.stealth_tunnel.dig_progress.take());
            let _ = mors_dig::work(game, dp, &mut done);
            runtime::with(|rt| {
                rt.modules.stealth_tunnel.dig_progress = done;
                rt.modules.stealth_tunnel.walk = false;
                rt.modules.stealth_tunnel.jump = false;
                rt.modules.stealth_tunnel.status = format!("Digging {} {} {}", dp[0], dp[1], dp[2]);
            });
            return;
        }
    }

    // 3) Advance into the cleared tunnel cell!
    runtime::with(|rt| {
        let s = &mut rt.modules.stealth_tunnel;
        s.dig_progress = None;
        s.walk = true;
        s.jump = plan.dy > 0;
        s.sneak = false;
        s.status = match target {
            Some(g) => format!("Tunneling -> {} {} {}", g[0], g[1], g[2]),
            None => "Tunneling straight".into(),
        };
    });
}

fn dist_sq(eye: [f64; 3], p: [i32; 3]) -> f64 {
    let dx = f64::from(p[0]) + 0.5 - eye[0];
    let dy = f64::from(p[1]) + 0.5 - eye[1];
    let dz = f64::from(p[2]) + 0.5 - eye[2];
    dx * dx + dy * dy + dz * dz
}

// -----------------------------------------------------------------------------
// .tunnel Commands
// -----------------------------------------------------------------------------

pub(in crate::game) fn command(game: &mut Game<'_>, args: &[&str]) -> Vec<String> {
    let sub = args.first().map(|s| s.to_ascii_lowercase());
    let dim = dim_id(game);
    match sub.as_deref() {
        Some("wp" | "waypoint") => {
            if args.len() < 2 {
                ask_window();
                return vec!["Opening Stealth Tunnel waypoint picker...".into()];
            }
            let name = args[1..].join(" ");
            let resolved = runtime::with(|rt| {
                let r = resolve_waypoint(&rt.modules.waypoints.book, &name, dim);
                if r.is_some() {
                    let _ = rt.registry.set(st::ID, "target_mode", ::mors::core::setting::Value::Choice(0));
                    let _ = rt.registry.set(st::ID, "waypoint", ::mors::core::setting::Value::Text(name.clone()));
                }
                r
            });
            match resolved {
                Some(p) => vec![format!("Stealth Tunnel waypoint '{name}' -> {} {} {} ({})", p[0], p[1], p[2], short_dim(dim))],
                None => vec![format!("Waypoint '{name}' not found or unreachable from {}. See .tunnel list.", short_dim(dim))],
            }
        }
        Some("goto" | "coords") => {
            if args.len() < 4 {
                return vec!["Use .tunnel goto <x> <y> <z>".into()];
            }
            let Ok(x) = args[1].parse::<i64>() else { return vec!["X must be an integer.".into()] };
            let Ok(y) = args[2].parse::<i64>() else { return vec!["Y must be an integer.".into()] };
            let Ok(z) = args[3].parse::<i64>() else { return vec!["Z must be an integer.".into()] };
            runtime::with(|rt| {
                let _ = rt.registry.set(st::ID, "target_mode", ::mors::core::setting::Value::Choice(1));
                let _ = rt.registry.set(st::ID, "target_x", ::mors::core::setting::Value::Int(x));
                let _ = rt.registry.set(st::ID, "target_y", ::mors::core::setting::Value::Int(y.clamp(-64, 320)));
                let _ = rt.registry.set(st::ID, "target_z", ::mors::core::setting::Value::Int(z));
                if let Some(i) = rt.registry.index(st::ID) {
                    rt.registry.set_on(i, true);
                }
            });
            vec![format!("Stealth Tunnel targeting {x} {y} {z} (enabled).")]
        }
        Some("straight") => {
            runtime::with(|rt| {
                let _ = rt.registry.set(st::ID, "target_mode", ::mors::core::setting::Value::Choice(2));
                rt.modules.stealth_tunnel.straight_dir = None;
            });
            vec!["Stealth Tunnel target set to straight ahead.".into()]
        }
        Some("list") => runtime::with(|rt| {
            let mut out = Vec::new();
            for w in &rt.modules.waypoints.book.points {
                if let Some(p) = waypoints::placed(w, dim, true) {
                    out.push(format!(
                        "- {} [{}] -> {} {} {}",
                        w.name,
                        short_dim(&w.dim),
                        p[0].floor() as i32,
                        p[1].floor() as i32,
                        p[2].floor() as i32
                    ));
                }
            }
            if out.is_empty() {
                vec!["No waypoints saved in compatible dimensions.".into()]
            } else {
                out
            }
        }),
        Some("clear") => {
            runtime::with(|rt| {
                rt.modules.stealth_tunnel.backfill.clear();
                rt.modules.stealth_tunnel.seen_solids.clear();
            });
            vec!["Stealth Tunnel backfill queue cleared.".into()]
        }
        Some("stop" | "off") => {
            stop_baritone(game);
            restore_offhand_pickaxe(game);
            runtime::with(|rt| {
                if let Some(i) = rt.registry.index(st::ID) {
                    rt.registry.set_on(i, false);
                }
                rt.modules.stealth_tunnel.reset_all();
            });
            vec!["Stealth Tunnel stopped.".into()]
        }
        Some("status") | None => runtime::with(|rt| {
            let on = rt.registry.is_on(st::ID);
            let s = &rt.modules.stealth_tunnel;
            vec![format!(
                "Stealth Tunnel: {} | size={} | queued={} | status={}",
                if on { "ON" } else { "OFF" },
                rt.registry.choice(st::ID, "size"),
                s.backfill.entries.len(),
                if s.status.is_empty() { "idle" } else { s.status.as_str() }
            )]
        }),
        _ => vec!["Use .tunnel [wp [name]|goto <x> <y> <z>|straight|list|status|clear|stop]".into()],
    }
}
