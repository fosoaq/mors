//! Stealth Tunnel, the game side: digs a stretch of 2x1 corridor at a run (a local A* planner
//! avoids lava, bedrock, caves and falling ceilings), runs back to its start, then walks
//! through again looking back and putting every block where it was. Server-confirmed backfill,
//! Mending repair (XP bottles or carried XP ore + non-Silk pickaxe), shulker boxes, the way and
//! hazards in the world, and a HUD card.
//! Added as `crate::game::remote::mors_tunnel`.

use std::collections::{HashMap, HashSet};
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, Ordering},
};

use crate::game::remote::{mors_build, mors_dig, mors_seed};
use crate::game::{Game, Screen};
use ::mors::core::modules::stealth_tunnel::{
    self as st, AltitudeMode, BACKFILL_REACH, BackfillStatus, CONFIRM_TIMEOUT_TICKS, CellKind, DIRS6, HOLD_REACH,
    HazardKind, Phase, PickCandidate, PlanConfig, RotationMode, ShulkerPurpose, ShulkerSession, ShulkerStage, Stage,
    TargetMode, ToolAction, TunnelAct, WaypointOption, WaypointPicker, aim_angles, axis_preferred_faces,
    block_dig_cost, cardinal_from_yaw, dig_cells_for_step, dir_index_from_vec, dist_sq_block, evaluate_tools,
    fallback_item_id, is_falling_block, is_liquid_block, is_never_restorable, is_protected_from_stash,
    is_restorable_block, is_shovel_block, is_shulker_item, is_stash_drop_priority, is_unbreakable_block, is_xp_ore,
    loose_matching_items_for, mob_in_cell, needs_silk_for_exact_drop, normalize_drop_to_block, plan_corridor,
    pocket_candidates, resolve_waypoint, run, step_angles, xp_ore_drop_item, xp_ore_priority, yaw_for_dir,
};
use ::mors::core::modules::stealth_tunnel::{Gate, GateStage, gate_wall, is_crawl_trapdoor};
use ::mors::core::modules::waypoints;
use ::mors::core::scene::{Scene, Shape};
use ::mors::core::{NoticeKind, runtime};
use horizon_client::chunk::Chunk;
use horizon_client::menu::Input;
use horizon_client::streaming::{ChunkGenerator as _, Proto};
use horizon_protocol::packets::Empty;
use horizon_protocol::packets::play::{self, Serverbound as S};

const OVERWORLD: &str = "minecraft:overworld";
const NETHER: &str = "minecraft:the_nether";
const END: &str = "minecraft:the_end";
const MAX_CACHED_SEED_CHUNKS: usize = 16;
const MAX_INFLIGHT_SEED_CHUNKS: usize = 2;
const DIG_REACH_SQ: f64 = 20.25; // 4.5^2
const PLACE_REACH: f64 = 4.5;
const SHULKER_CONTAINER: usize = 300;
const SHULKER_SLOTS: usize = 27;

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

fn seed_block_info(game: &Game<'_>, seed: i64, dim: &str, pos: [i32; 3]) -> Option<(String, Option<String>)> {
    let (cx, cz) = (pos[0] >> 4, pos[2] >> 4);
    let Some(chunk) = seed_chunk_lookup(dim, seed, cx, cz) else {
        ensure_seed_chunk(game, seed, dim, cx, cz);
        return None;
    };
    let sid = horizon_world::registry::BlockStateId(chunk.get(pos[0] & 15, pos[1], pos[2] & 15));
    let state = game.pack.assets.registry.state(sid)?;
    Some((state.name.clone(), state.properties.get("axis").cloned()))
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
        let keep_y = AltitudeMode::from_choice(rt.registry.choice(st::ID, "altitude")) != AltitudeMode::MatchTarget;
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
                let dz = p[2] - here[2];
                let dist_m = if keep_y {
                    (dx * dx + dz * dz).sqrt()
                } else {
                    let dy = p[1] - here[1];
                    (dx * dx + dy * dy + dz * dz).sqrt()
                };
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
        WaypointPicker::new(entries, current, keep_y)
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
                    rt.modules.stealth_tunnel.retarget();
                    rt.registry.notify(
                        NoticeKind::Info,
                        ::mors::core::lang::trf("Stealth Tunnel target -> {name}", &[("name", &name)]),
                    );
                });
                close = true;
            }
        }
    }
    close
}

// -----------------------------------------------------------------------------
// World, Inventory, Tool & Placement Helpers
// -----------------------------------------------------------------------------

fn own_menu_ready(game: &Game<'_>) -> bool {
    game.container.is_none()
        && game.station.is_none()
        && game.carried.is_none()
        && matches!(game.screen, Screen::Playing | Screen::Inventory)
}

fn world_block_info(game: &Game<'_>, pos: [i32; 3]) -> Option<(String, Option<String>)> {
    let sid = game.world.block(pos[0], pos[1], pos[2]);
    let state = game.pack.assets.registry.state(sid)?;
    Some((state.name.clone(), state.properties.get("axis").cloned()))
}

fn world_block_name(game: &Game<'_>, pos: [i32; 3]) -> Option<String> {
    world_block_info(game, pos).map(|(n, _)| n)
}

fn uses_click(game: &Game<'_>, pos: [i32; 3]) -> bool {
    world_block_name(game, pos).is_some_and(|name| {
        let n = name.strip_prefix("minecraft:").unwrap_or(&name);
        n.ends_with("_bed")
            || n.ends_with("chest")
            || n.ends_with("shulker_box")
            || n.ends_with("door")
            || n.ends_with("_button")
            || n.ends_with("fence_gate")
            || n.ends_with("anvil")
            || matches!(
                n,
                "barrel"
                    | "crafting_table"
                    | "furnace"
                    | "smoker"
                    | "blast_furnace"
                    | "lever"
                    | "brewing_stand"
                    | "enchanting_table"
                    | "respawn_anchor"
                    | "hopper"
                    | "dispenser"
                    | "dropper"
            )
    })
}

fn inventory_counts(game: &Game<'_>) -> HashMap<String, u32> {
    let mut map = HashMap::new();
    for i in 0..36 {
        if let Some(s) = game.stack_in(i) {
            *map.entry(s.item.to_string()).or_insert(0) += s.count;
        }
    }
    map
}

fn empty_slot_count(game: &Game<'_>) -> usize {
    (0..36).filter(|&i| game.stack_in(i).is_none()).count()
}

fn has_room_for_item(game: &Game<'_>, item_id: &str, min_free_slots: usize) -> bool {
    let has_partial = (0..36).any(|i| game.stack_in(i).is_some_and(|s| s.item.as_ref() == item_id && s.count < 64));
    if has_partial {
        return true;
    }
    empty_slot_count(game) > min_free_slots || (min_free_slots == 0 && empty_slot_count(game) > 0)
}

fn classify_cell(
    game: &Game<'_>,
    pos: [i32; 3],
    has_silk: bool,
    inv: &HashMap<String, u32>,
    strict_stealth: bool,
) -> CellKind {
    if game.world.chunks.get_chunk(pos[0] >> 4, pos[2] >> 4).is_none() {
        return CellKind::Unloaded;
    }
    let Some(name) = world_block_name(game, pos) else {
        return CellKind::Air;
    };
    if is_liquid_block(&name) {
        return CellKind::Liquid;
    }
    if is_unbreakable_block(&name) {
        return CellKind::Unbreakable;
    }
    if mors_build::open(game, pos) {
        return CellKind::Air;
    }
    let falling = is_falling_block(&name);
    let unrestorable = if strict_stealth {
        is_never_restorable(&name)
            || (!has_silk
                && needs_silk_for_exact_drop(&name)
                && inv.get(&normalize_drop_to_block(&name)).copied().unwrap_or(0) == 0)
    } else {
        false
    };
    CellKind::Solid { dig_cost: block_dig_cost(&name), falling, unrestorable }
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
        let durability = if game.creative || max == 0 { u32::MAX } else { max.saturating_sub(stack.damage) };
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

fn best_shovel_slot(game: &Game<'_>, prefer_silk: bool, min_durability: u32) -> Option<usize> {
    let items = game.items();
    (0..36usize)
        .filter_map(|slot| {
            let stack = game.stack_in(slot)?;
            let short = stack.item.strip_prefix("minecraft:").unwrap_or(&stack.item);
            if !short.ends_with("_shovel") {
                return None;
            }
            let max = horizon_items::durability::stack_max_damage(items, stack);
            let dur = if game.creative || max == 0 { u32::MAX } else { max.saturating_sub(stack.damage) };
            (dur > min_durability).then(|| {
                (
                    (stack.enchantment_level("minecraft:silk_touch") > 0) == prefer_silk,
                    stack.enchantment_level("minecraft:efficiency"),
                    dur,
                    slot,
                )
            })
        })
        .max()
        .map(|(_, _, _, slot)| slot)
}

fn hotbar_destination(game: &Game<'_>) -> usize {
    for i in 0..9 {
        if game.stack_in(i).is_none() {
            return i;
        }
    }
    for i in (0..9).rev() {
        let is_tool = game
            .stack_in(i)
            .is_some_and(|s| s.item.ends_with("_pickaxe") || s.item.ends_with("_shovel") || s.item.ends_with("_sword"));
        if !is_tool {
            return i;
        }
    }
    8
}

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
    let ok = crate::game::mors_sort::tweak_click(game, slot, hb as i32, Input::Swap);
    if ok {
        game.selected = hb;
        game.remote_send_carried();
    }
    ok
}

fn find_block_slot(game: &mut Game<'_>, expected: &str, strict_stealth: bool, fallback_choice: &str) -> Option<usize> {
    let want_norm = normalize_drop_to_block(expected);
    let mut try_names = vec![want_norm];
    if !strict_stealth {
        for alt in loose_matching_items_for(expected) {
            if !try_names.iter().any(|s| s == alt) {
                try_names.push(alt.to_owned());
            }
        }
        if let Some(fb) = fallback_item_id(fallback_choice)
            && !try_names.iter().any(|s| s == fb)
        {
            try_names.push(fb.to_owned());
        }
    }

    // 1) Hotbar
    for target in &try_names {
        if let Some(slot) = mors_build::block_slot(game, |item| {
            item == target && (strict_stealth || mors_build::full_block(game, item))
        }) {
            return Some(slot);
        }
    }
    // 2) Main inventory (9..36) -> pull into hotbar
    if own_menu_ready(game) {
        for target in &try_names {
            if let Some(inv_slot) = (9..36).find(|&i| {
                game.stack_in(i).is_some_and(|s| {
                    s.item.as_ref() == target && (strict_stealth || mors_build::full_block(game, &s.item))
                })
            }) {
                let hb = hotbar_destination(game);
                if crate::game::mors_sort::tweak_click(game, inv_slot, hb as i32, Input::Swap) {
                    return Some(hb);
                }
            }
        }
    }
    // 3) Only when strict_stealth is OFF and fallback == "any"
    if !strict_stealth && fallback_choice == "any" {
        return mors_build::block_slot(game, |item| mors_build::full_block(game, item));
    }
    None
}

/// Finds a visible neighbor face to click in order to place a block into `pos`, preserving `axis`
/// orientation where possible and checking line-of-sight from `eye`.
#[derive(Clone, Copy, Debug)]
struct PlacePlan {
    neighbor: [i32; 3],
    face: i32,
    cursor: [f32; 3],
    hit_world: [f64; 3],
}

fn find_visible_place_face(
    game: &Game<'_>,
    eye: [f64; 3],
    pos: [i32; 3],
    expected_axis: Option<&str>,
    attempt: u8,
) -> Option<PlacePlan> {
    let base_order = axis_preferred_faces(expected_axis);
    let rot = (attempt as usize) % 6;

    // Pass 1: strict line-of-sight facing eye; Pass 2: facing eye without strict ray hit (handles grazing angles).
    for strict_los in [true, false] {
        for k in 0..6 {
            let d = base_order[(k + rot) % 6];
            let offset = DIRS6[d];
            let neighbor = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
            if mors_build::open(game, neighbor) || uses_click(game, neighbor) {
                continue;
            }
            let face = (d ^ 1) as i32;
            let normal = DIRS6[face as usize];
            let cursor = [0.5 + 0.5 * normal[0] as f32, 0.5 + 0.5 * normal[1] as f32, 0.5 + 0.5 * normal[2] as f32];
            let hit_world = [
                f64::from(neighbor[0]) + f64::from(cursor[0]),
                f64::from(neighbor[1]) + f64::from(cursor[1]),
                f64::from(neighbor[2]) + f64::from(cursor[2]),
            ];
            let to_hit = [hit_world[0] - eye[0], hit_world[1] - eye[1], hit_world[2] - eye[2]];
            let dist = (to_hit[0] * to_hit[0] + to_hit[1] * to_hit[1] + to_hit[2] * to_hit[2]).sqrt();
            if dist > PLACE_REACH || dist < 1e-4 {
                continue;
            }
            // Vector from hit back to eye must have positive dot with face normal.
            let facing_dot = (-to_hit[0]) * f64::from(normal[0])
                + (-to_hit[1]) * f64::from(normal[1])
                + (-to_hit[2]) * f64::from(normal[2]);
            if facing_dot <= 0.02 {
                continue;
            }
            if strict_los {
                let dir = [to_hit[0] / dist, to_hit[1] / dist, to_hit[2] / dist];
                let ok = game.clip_ray(eye, dir, dist + 0.08).is_none_or(|h| h.pos == neighbor);
                if !ok {
                    continue;
                }
            }
            return Some(PlacePlan { neighbor, face, cursor, hit_world });
        }
    }
    None
}

fn send_place_plan(game: &mut Game<'_>, plan: PlacePlan) {
    game.remote_send_carried();
    let seq = game.next_sequence();
    game.send(S::UseItemOn(play::UseItemOn {
        hand: 0,
        pos: plan.neighbor,
        face: plan.face,
        cursor: plan.cursor,
        inside: false,
        world_border: false,
        sequence: seq,
    }));
    game.swing_arm();
    game.send(S::Punch(Empty));
}

/// Smoothly (or instantly in Snap mode) rotates `game.yaw`/`game.pitch` toward `target_world`.
/// Returns true once aligned AND settled for 1 tick so server rotation matches camera look.
fn rotate_camera_to(game: &mut Game<'_>, s: &st::Settings, eye: [f64; 3], target_world: [f64; 3]) -> bool {
    let (ty, tp) = aim_angles(eye, target_world);
    rotate_camera_angles(game, s, ty, tp)
}

fn rotate_camera_angles(game: &mut Game<'_>, s: &st::Settings, ty: f32, tp: f32) -> bool {
    let max_step = match s.rotation {
        RotationMode::Smooth => s.turn_speed,
        RotationMode::Snap => 360.0,
    };
    let (ny, np, reached) = step_angles(game.yaw, game.pitch, ty, tp, max_step);
    game.yaw = st::wrap_deg(ny);
    game.pitch = np;
    let settled = runtime::with(|rt| {
        if reached {
            let was = rt.modules.stealth_tunnel.aim_settled;
            rt.modules.stealth_tunnel.aim_settled = true;
            was
        } else {
            rt.modules.stealth_tunnel.aim_settled = false;
            false
        }
    });
    reached && settled
}

/// Whether a mob stands in the block cell `pos`: the server never puts a block into one.
fn mob_stands_in(game: &Game<'_>, pos: [i32; 3]) -> bool {
    let me = game.player.as_ref().map(|p| p.entity_id as i64);
    game.mobs.iter().any(|m| {
        !m.removed
            && m.alive()
            && Some(m.id as i64) != me
            && mob_in_cell([m.position.x, m.position.y, m.position.z], m.kind.width, m.kind.height, pos)
    })
}

fn pause_with_notice(game: &mut Game<'_>, key: &str, msg: String, kind: NoticeKind) {
    // A pause in the middle of a repair gives the off hand back.
    restore_offhand_pickaxe(game);
    if let Some((old, _)) = runtime::with(|rt| rt.modules.stealth_tunnel.dig_progress.take()) {
        game.send(S::PlayerAction(play::PlayerAction { action: 2, pos: old, direction: 1, sequence: 0 }));
    }
    runtime::with(|rt| {
        let st = &mut rt.modules.stealth_tunnel;
        st.reset_motion();
        st.phase = Phase::Paused;
        st.status = msg.clone();
        st.pause_reason = Some(msg.clone());
        if st.notified_key != key {
            st.notified_key = key.to_owned();
            rt.registry.notify(kind, msg);
        }
    });
}

// -----------------------------------------------------------------------------
// 1x1: the way down into the crawl
// -----------------------------------------------------------------------------

/// How long a step of the way down may take before the tunnel pauses.
const GATE_PATIENCE: u32 = 90;

/// Crawling now: the swimming pose, 0.6 high, eyes at 0.4.
fn crawling(game: &Game<'_>) -> bool {
    game.player.as_ref().is_some_and(|p| p.pose == horizon_client::pose::Pose::Swimming)
}

/// The slot of a trapdoor the hand can open, the hotbar first.
fn trapdoor_slot(game: &Game<'_>) -> Option<usize> {
    (0..36usize).find(|&i| game.stack_in(i).is_some_and(|s| is_crawl_trapdoor(&s.item)))
}

fn trapdoors_carried(game: &Game<'_>) -> u32 {
    (0..36usize).filter_map(|i| game.stack_in(i)).filter(|s| is_crawl_trapdoor(&s.item)).map(|s| s.count).sum()
}

/// The trapdoor standing in `pos`: whether it is open, or `None` when what stands there is not one.
fn trapdoor_at(game: &Game<'_>, pos: [i32; 3]) -> Option<bool> {
    let sid = game.world.block(pos[0], pos[1], pos[2]);
    let state = game.pack.assets.registry.state(sid)?;
    state.name.ends_with("_trapdoor").then(|| state.properties.get("open").is_some_and(|v| v == "true"))
}

/// Right click on the block `pos`: a trapdoor opens or closes.
fn use_block(game: &mut Game<'_>, pos: [i32; 3]) {
    game.remote_send_carried();
    let seq = game.next_sequence();
    game.send(S::UseItemOn(play::UseItemOn {
        hand: 0,
        pos,
        face: 1,
        cursor: [0.5, 0.2, 0.5],
        inside: false,
        world_border: false,
        sequence: seq,
    }));
    game.swing_arm();
}

fn set_gate(g: Option<Gate>) {
    state(|t| t.gate = g);
}

/// Whether the walk to trail index `next` has to start with the way down: the body is upright, and the
/// cell has a solid roof right over its feet.
fn gate_needed(game: &Game<'_>, run: &Run, here: [i32; 3], next: usize, cell: [i32; 3]) -> bool {
    run.s.crawl
        && !run.crawling
        && cell[1] >= here[1]
        && cell[1] - here[1] <= 1
        && next != run.at
        && !mors_build::open(game, [cell[0], cell[1] + 1, cell[2]])
}

/// The trapdoor is gone but for a note: the tunnel ends, or is turned off, with it still up.
fn abandon_gate(game: &Game<'_>) {
    let Some(g) = state(|t| t.gate.take()) else { return };
    if trapdoor_at(game, g.trap).is_some() {
        let [x, y, z] = g.trap;
        runtime::with(|rt| {
            rt.registry.notify(
                NoticeKind::Warn,
                ::mors::core::lang::trf(
                    "Stealth Tunnel: a trapdoor is left at {x} {y} {z}",
                    &[("x", &x.to_string()), ("y", &y.to_string()), ("z", &z.to_string())],
                ),
            )
        });
    }
}

/// The way down into the crawl, a stage a tick. `false` while the normal work of the tunnel goes on
/// (crawling on, or no pickaxe to cut with).
fn handle_gate(game: &mut Game<'_>, run: &Run) -> bool {
    let Some(mut g) = state(|t| t.gate.clone()) else { return false };
    let trail = state(|t| t.trail.clone());
    if g.index >= trail.len() || g.from >= trail.len() {
        set_gate(None);
        return false;
    }
    g.waited += 1;
    let here = trail[g.from];
    let way = [g.cell[0] - here[0], g.cell[2] - here[2]];
    let mut turned = false;
    let [x, y, z] = g.trap;
    let patience = if g.stage == GateStage::Break { GATE_PATIENCE * 4 } else { GATE_PATIENCE };
    if g.waited > patience && g.stage != GateStage::Leave {
        let why = match g.stage {
            GateStage::Dig => "can't dig out the head of the cell to crawl into",
            GateStage::Place => "can't set the trapdoor",
            GateStage::Open => "can't open the trapdoor",
            GateStage::Enter => "can't get under the trapdoor",
            GateStage::Close => "can't get down into the crawl",
            GateStage::Break | GateStage::Collect | GateStage::Leave => "can't take the trapdoor back",
        };
        g.waited = 0;
        set_gate(Some(g));
        pause_with_notice(
            game,
            "crawl_gate",
            ::mors::core::lang::trf(
                "Stealth Tunnel paused: {why} at {x} {y} {z} (.tunnel resume to try again)",
                &[
                    ("why", &::mors::core::lang::tr(why)),
                    ("x", &x.to_string()),
                    ("y", &y.to_string()),
                    ("z", &z.to_string()),
                ],
            ),
            NoticeKind::Warn,
        );
        return true;
    }
    state(|t| {
        t.keys = run::Keys::default();
        t.phase = Phase::Digging;
        t.status = "Getting down to crawl".into();
    });
    let center = [f64::from(x) + 0.5, f64::from(y) + 0.5, f64::from(z) + 0.5];
    match g.stage {
        GateStage::Dig => {
            if mors_build::open(game, g.trap) {
                g.to(GateStage::Place);
            } else {
                let Some(pick) = run.pick else { return false };
                if dist_sq_block(run.eye, g.trap) > DIG_REACH_SQ {
                    g.to(GateStage::Place);
                } else {
                    let inv = inventory_counts(game);
                    match break_cell(game, &run.cutter(), g.trap, way, g.index, pick, &inv, &mut turned) {
                        Cut::Broke(_) | Cut::Busy => {}
                        Cut::Reroute => {
                            set_gate(Some(g));
                            pause_with_notice(
                                game,
                                "crawl_gate",
                                ::mors::core::lang::trf(
                                    "Stealth Tunnel paused: the head of the cell at {x} {y} {z} can't be dug out (bedrock or liquid)",
                                    &[("x", &x.to_string()), ("y", &y.to_string()), ("z", &z.to_string())],
                                ),
                                NoticeKind::Warn,
                            );
                            return true;
                        }
                    }
                }
            }
        }
        GateStage::Place => {
            if trapdoor_at(game, g.trap).is_some() {
                g.to(GateStage::Open);
            } else if !mors_build::open(game, g.trap) {
                // Something else stands there: dig it out.
                g.to(GateStage::Dig);
            } else if let Some(slot) = trapdoor_slot(game) {
                let wall = gate_wall(here, g.cell, |p| !mors_build::open(game, p) && !uses_click(game, p));
                let Some(d) = wall else {
                    set_gate(Some(g));
                    pause_with_notice(
                        game,
                        "crawl_gate",
                        ::mors::core::lang::trf(
                            "Stealth Tunnel paused: no wall to set the trapdoor against at {x} {y} {z}",
                            &[("x", &x.to_string()), ("y", &y.to_string()), ("z", &z.to_string())],
                        ),
                        NoticeKind::Warn,
                    );
                    return true;
                };
                // The body must stand clear of the cell: a block is not set into the player.
                if (run.pos[0] - center[0]).abs() < 0.8 && (run.pos[2] - center[2]).abs() < 0.8 {
                    steer(game, run, g.from, false, true, &mut turned);
                    set_gate(Some(g));
                    return true;
                }
                g.wall = Some(d);
                let neighbor = [x + DIRS6[d][0], y, z + DIRS6[d][2]];
                let face = (d ^ 1) as i32;
                let normal = DIRS6[face as usize];
                // Low on the wall: the trapdoor lies in the lower half of the cell.
                let cursor = [0.5 + 0.5 * normal[0] as f32, 0.25, 0.5 + 0.5 * normal[2] as f32];
                let hit_world = [
                    f64::from(neighbor[0]) + f64::from(cursor[0]),
                    f64::from(neighbor[1]) + f64::from(cursor[1]),
                    f64::from(neighbor[2]) + f64::from(cursor[2]),
                ];
                if rotate_camera_to(game, &run.s, run.eye, hit_world)
                    && g.waited % 6 == 0
                    && bring_and_select(game, slot)
                {
                    send_place_plan(game, PlacePlan { neighbor, face, cursor, hit_world });
                }
            } else {
                set_gate(Some(g));
                pause_with_notice(
                    game,
                    "no_trapdoor",
                    ::mors::core::lang::tr(
                        "Stealth Tunnel paused: carry a trapdoor to crawl (or set Tunnel size to 2x1)",
                    )
                    .into_owned(),
                    NoticeKind::Warn,
                );
                return true;
            }
        }
        GateStage::Open => match trapdoor_at(game, g.trap) {
            None => g.to(GateStage::Place),
            Some(true) => g.to(GateStage::Enter),
            Some(false) => {
                if rotate_camera_to(game, &run.s, run.eye, center) && g.waited % 6 == 0 {
                    use_block(game, g.trap);
                }
            }
        },
        GateStage::Enter => {
            if trapdoor_at(game, g.trap).is_none() {
                g.to(GateStage::Place);
            } else if steer(game, run, g.index, true, true, &mut turned) && run.at == g.index {
                g.to(GateStage::Close);
            }
        }
        GateStage::Close => {
            if crawling(game) && trapdoor_at(game, g.trap) == Some(false) {
                g.to(GateStage::Leave);
            } else if trapdoor_at(game, g.trap).is_none() {
                g.to(GateStage::Place);
            } else if g.waited > 3 && trapdoor_at(game, g.trap) == Some(true) {
                // The keys of the walk in are long released: no sneaking, so the click works.
                if rotate_camera_to(game, &run.s, run.eye, center) && g.waited % 6 == 0 {
                    use_block(game, g.trap);
                }
            }
        }
        GateStage::Leave => {
            // Crawling on: the rest of the tunnel's work goes on until the body has left the cell.
            if trapdoor_at(game, g.trap).is_none() {
                set_gate(None);
                return false;
            }
            if run.at != g.index {
                g.to(GateStage::Break);
            } else {
                set_gate(Some(g));
                return false;
            }
        }
        GateStage::Break => {
            if trapdoor_at(game, g.trap).is_none() {
                g.to(GateStage::Collect);
            } else {
                let axe = (0..36usize).find(|&i| game.stack_in(i).is_some_and(|s| s.item.ends_with("_axe")));
                let Some(tool) = axe.or(run.pick) else { return false };
                if rotate_camera_to(game, &run.s, run.eye, center) && bring_and_select(game, tool) {
                    let mut done = state(|t| t.dig_progress.take());
                    let broke = mors_dig::work(game, g.trap, &mut done);
                    state(|t| t.dig_progress = if broke == Some(false) { done } else { None });
                }
            }
        }
        GateStage::Collect => {
            if trapdoors_carried(game) >= g.carried {
                set_gate(None);
                return true;
            }
            // Still lying about: walk to it, into the cell where it fell.
            let lies = game.dropped.iter().any(|d| is_crawl_trapdoor(&d.stack.item));
            if lies && g.waited > 20 {
                steer(game, run, g.index, false, true, &mut turned);
            } else if g.waited > 60 {
                set_gate(None);
                runtime::with(|rt| {
                    rt.registry.notify(
                        NoticeKind::Warn,
                        ::mors::core::lang::trf(
                            "Stealth Tunnel: a trapdoor was not picked up at {x} {y} {z}",
                            &[("x", &x.to_string()), ("y", &y.to_string()), ("z", &z.to_string())],
                        ),
                    );
                });
                return true;
            }
        }
    }
    set_gate(Some(g));
    true
}

// -----------------------------------------------------------------------------
// Zero-Trace Auto-Repair Helpers (XP Bottles + Carried XP Ores)
// -----------------------------------------------------------------------------

/// Puts the Mending pickaxe back from the off hand, and the off hand as it was before the repair.
fn restore_offhand_pickaxe(game: &mut Game<'_>) {
    let (origin, prev) = runtime::with(|rt| {
        (rt.modules.stealth_tunnel.repair_origin_slot, rt.modules.stealth_tunnel.repair_prev_offhand.clone())
    });
    if origin.is_none() {
        return;
    }
    let off_is_pick = game.offhand.as_ref().is_some_and(|s| s.item.ends_with("_pickaxe"));
    if !off_is_pick {
        forget_repair_origin();
        return;
    }
    if !own_menu_ready(game) {
        return;
    }
    // A slot that holds the old off-hand item, or is free: a swap with any other slot would put that
    // into the off hand (the block to seal with takes the free hotbar slot while the pickaxe is away).
    let names: Vec<Option<String>> = (0..36usize).map(|i| game.stack_in(i).map(|s| s.item.to_string())).collect();
    let slots: Vec<Option<&str>> = names.iter().map(|n| n.as_deref()).collect();
    let Some(dst) = st::offhand_return_slot(origin, prev.as_deref(), &slots) else {
        // No room anywhere: the pickaxe stays in the off hand, nothing is swapped out of place.
        return;
    };
    if crate::game::mors_sort::tweak_click(game, dst, 40, Input::Swap) {
        forget_repair_origin();
    }
}

fn forget_repair_origin() {
    runtime::with(|rt| {
        rt.modules.stealth_tunnel.repair_origin_slot = None;
        rt.modules.stealth_tunnel.repair_prev_offhand = None;
    });
}

fn find_carried_xp_ore(game: &Game<'_>) -> Option<(usize, String)> {
    (0..36usize)
        .filter_map(|slot| {
            let stack = game.stack_in(slot)?;
            let prio = xp_ore_priority(&stack.item)?;
            Some((prio, slot, stack.item.to_string()))
        })
        .max_by_key(|(prio, _, _)| *prio)
        .map(|(_, slot, item)| (slot, item))
}

fn find_nearest_natural_xp_ore(game: &Game<'_>, eye: [f64; 3], feet: [i32; 3]) -> Option<([i32; 3], String)> {
    let mut best: Option<(f64, [i32; 3], String)> = None;
    for dx in -4..=4 {
        for dy in -2..=3 {
            for dz in -4..=4 {
                let pos = [feet[0] + dx, feet[1] + dy, feet[2] + dz];
                let d2 = dist_sq_block(eye, pos);
                if d2 > DIG_REACH_SQ {
                    continue;
                }
                if let Some(name) = world_block_name(game, pos)
                    && is_xp_ore(&name)
                    && best.as_ref().is_none_or(|(bd, _, _)| d2 < *bd)
                {
                    best = Some((d2, pos, name));
                }
            }
        }
    }
    best.map(|(_, p, n)| (p, n))
}

fn find_repair_workbench_cell(
    game: &Game<'_>,
    eye: [f64; 3],
    feet: [i32; 3],
    history: &[[f64; 3]],
) -> Option<[i32; 3]> {
    let mut candidates = Vec::new();
    for d in st::CARDINALS {
        for dy in [0, 1] {
            let p = [feet[0] + d[0], feet[1] + dy, feet[2] + d[2]];
            if !mors_build::open(game, p) {
                continue;
            }
            if st::overlaps_any_body(history, p, crawling(game)) {
                continue;
            }
            if dist_sq_block(eye, p) > 10.0 {
                continue;
            }
            if find_visible_place_face(game, eye, p, None, 0).is_some() {
                candidates.push((dy, p));
            }
        }
    }
    // Prefer feet height (dy=0) so drops land right beside the player.
    candidates.sort_by_key(|(dy, _)| *dy);
    candidates.first().map(|(_, p)| *p)
}

/// No open cell beside the player for the XP ore: digs one out of the wall (never the way ahead, never
/// next to a liquid or under a falling block) and queues it for sealing. `false` when no cell beside
/// can be dug out like that, or the server won't let it be.
fn dig_repair_pocket(game: &mut Game<'_>, s: &st::Settings, eye: [f64; 3], feet: [i32; 3], pick_slot: usize) -> bool {
    let ahead = state(|t| t.straight_dir).unwrap_or_else(|| cardinal_from_yaw(game.yaw));
    let inv = inventory_counts(game);
    let fit = |p: [i32; 3]| {
        let solid = matches!(
            classify_cell(game, p, false, &inv, s.strict_stealth),
            CellKind::Solid { falling: false, unrestorable: false, .. }
        );
        let above = [p[0], p[1] + 1, p[2]];
        solid
            && dist_sq_block(eye, p) <= DIG_REACH_SQ
            && !world_block_name(game, above).is_some_and(|n| is_falling_block(&n) || is_liquid_block(&n))
            && !DIRS6.iter().any(|d| {
                world_block_name(game, [p[0] + d[0], p[1] + d[1], p[2] + d[2]]).is_some_and(|n| is_liquid_block(&n))
            })
    };
    let Some(dp) = pocket_candidates(feet, ahead).into_iter().find(|&p| fit(p)) else { return false };
    let Some((name, axis)) = world_block_info(game, dp) else { return false };
    let aim_pt = [f64::from(dp[0]) + 0.5, f64::from(dp[1]) + 0.5, f64::from(dp[2]) + 0.5];
    runtime::with(|rt| rt.modules.stealth_tunnel.status = "Digging room for the XP ore".into());
    if !rotate_camera_to(game, s, eye, aim_pt) || !bring_and_select(game, pick_slot) {
        return true;
    }
    // The exact original block is recorded before it is broken, as for the tunnel's own cells.
    state(|t| {
        let tick = t.tick_counter;
        let step = t.trail.len().saturating_sub(1);
        if t.backfill.record(dp, name, axis, tick, false, step) {
            t.blocks_dug += 1;
        }
    });
    let mut done = state(|t| t.dig_progress.take());
    let broke = mors_dig::work(game, dp, &mut done);
    state(|t| t.dig_progress = if broke == Some(false) { done } else { None });
    broke.is_some()
}

/// Whether the XP ore put down for Mending is still there. It stands in a cell of the tunnel.
fn repair_ore_standing(game: &Game<'_>) -> bool {
    runtime::with(|rt| rt.modules.stealth_tunnel.repair_ore_pos).is_some_and(|p| !mors_build::open(game, p))
}

fn handle_repair(
    game: &mut Game<'_>,
    s: &st::Settings,
    eye: [f64; 3],
    feet: [i32; 3],
    history: &[[f64; 3]],
    damaged_slot: usize,
) {
    runtime::with(|rt| {
        let st = &mut rt.modules.stealth_tunnel;
        st.keys = run::Keys::default();
        st.phase = Phase::Repairing;
    });

    // An XP ore still standing is mined first, whatever the pickaxe's durability says by now.
    let ore_standing = repair_ore_standing(game);

    // Ensure the damaged Mending pickaxe is in offhand so it absorbs XP orbs cleanly.
    let off_needs_mend = game.offhand.as_ref().is_some_and(|st_item| {
        if st_item.enchantment_level("minecraft:mending") == 0 {
            return false;
        }
        let max = horizon_items::durability::stack_max_damage(game.items(), st_item);
        max > 0 && max.saturating_sub(st_item.damage) < s.repair_to
    });

    if !off_needs_mend && !ore_standing {
        if !own_menu_ready(game) {
            return;
        }
        let prev = game.offhand.as_ref().map(|s| s.item.to_string());
        if crate::game::mors_sort::tweak_click(game, damaged_slot, 40, Input::Swap) {
            runtime::with(|rt| {
                let st = &mut rt.modules.stealth_tunnel;
                // A pickaxe put back later keeps what the first swap found in the off hand.
                if st.repair_origin_slot.is_none() {
                    st.repair_prev_offhand = prev;
                }
                st.repair_origin_slot = Some(damaged_slot);
            });
        }
        return;
    }

    // 1) XP Bottles (highest priority, zero trace).
    if s.use_xp_bottles {
        let bottle_slot = (0..9)
            .find(|&i| game.stack_in(i).is_some_and(|st_i| st_i.item.as_ref() == "minecraft:experience_bottle"))
            .or_else(|| {
                if !own_menu_ready(game) {
                    return None;
                }
                let inv = (9..36).find(|&i| {
                    game.stack_in(i).is_some_and(|st_i| st_i.item.as_ref() == "minecraft:experience_bottle")
                })?;
                let hb = hotbar_destination(game);
                let ok = crate::game::mors_sort::tweak_click(game, inv, 0, Input::Pickup)
                    && crate::game::mors_sort::tweak_click(game, hb, 0, Input::Pickup);
                if game.carried.is_some() {
                    crate::game::mors_sort::tweak_click(game, inv, 0, Input::Pickup);
                }
                ok.then_some(hb)
            });

        if let Some(slot) = bottle_slot {
            if !rotate_camera_angles(game, s, game.yaw, 78.0) {
                runtime::with(|rt| rt.modules.stealth_tunnel.status = "Aiming down for XP bottles".into());
                return;
            }
            let wait = runtime::with(|rt| {
                let w = &mut rt.modules.stealth_tunnel.xp_throw_cooldown;
                *w = w.saturating_sub(1);
                *w
            });
            if wait == 0 && bring_and_select(game, slot) {
                let seq = game.next_sequence();
                game.send(S::UseItem(play::UseItem { hand: 0, sequence: seq, yaw: game.yaw, pitch: game.pitch }));
                game.swing_arm();
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.xp_throw_cooldown = 3;
                    rt.modules.stealth_tunnel.status = "Repairing Mending pickaxe (XP bottles)".into();
                });
            }
            return;
        }
    }

    // 2) Carried XP Ore + non-Silk-Touch pickaxe (zero stealth trace: place in empty pocket & break!).
    let non_silk = pick_candidates(game)
        .into_iter()
        .filter(|p| !p.silk_touch && p.durability > s.min_durability)
        .max_by_key(|p| (p.efficiency, p.durability));

    if s.use_inventory_ores
        && let Some(ref ns_pick) = non_silk
    {
        let existing_ore = runtime::with(|rt| rt.modules.stealth_tunnel.repair_ore_pos);
        // Step 2a: If we already placed a temporary XP ore block, break it with non-Silk pickaxe.
        if let Some(ore_pos) = existing_ore {
            if !mors_build::open(game, ore_pos) {
                let aim_pt = [f64::from(ore_pos[0]) + 0.5, f64::from(ore_pos[1]) + 0.5, f64::from(ore_pos[2]) + 0.5];
                if !rotate_camera_to(game, s, eye, aim_pt) {
                    return;
                }
                if bring_and_select(game, ns_pick.slot) {
                    let mut done = runtime::with(|rt| rt.modules.stealth_tunnel.dig_progress.take());
                    let _ = mors_dig::work(game, ore_pos, &mut done);
                    runtime::with(|rt| {
                        rt.modules.stealth_tunnel.dig_progress = done;
                        rt.modules.stealth_tunnel.status = "Mining placed XP ore for Mending".into();
                    });
                }
                return;
            } else {
                // Ore broken! Wait a few ticks to absorb XP orbs & pick up drops before placing next.
                let wait = runtime::with(|rt| {
                    let st = &mut rt.modules.stealth_tunnel;
                    st.dig_progress = None;
                    if st.repair_wait == 0 {
                        st.repair_wait = 6;
                    } else {
                        st.repair_wait -= 1;
                    }
                    if st.repair_wait == 0 {
                        st.repair_ore_pos = None;
                    }
                    st.repair_wait
                });
                if wait > 0 {
                    runtime::with(|rt| rt.modules.stealth_tunnel.status = "Absorbing XP orbs...".into());
                    return;
                }
            }
        }

        // Step 2b: Place next carried XP ore into an open pocket cell (NOT recorded in backfill queue!).
        if let Some((ore_slot, ore_item)) = find_carried_xp_ore(game) {
            if let Some(drop_item) = xp_ore_drop_item(&ore_item)
                && !has_room_for_item(game, drop_item, 0)
            {
                if try_start_shulker(game, s, eye, feet, history, ShulkerPurpose::StashOverflow) {
                    return;
                }
                restore_offhand_pickaxe(game);
                pause_with_notice(
                    game,
                    "repair_inv_full",
                    ::mors::core::lang::trf(
                        "Repair paused: free an inventory slot for {item} drops",
                        &[("item", drop_item.strip_prefix("minecraft:").unwrap_or(drop_item))],
                    ),
                    NoticeKind::Warn,
                );
                return;
            }
            if let Some(spot) = find_repair_workbench_cell(game, eye, feet, history)
                && let Some(plan) = find_visible_place_face(game, eye, spot, None, 0)
            {
                if !rotate_camera_to(game, s, eye, plan.hit_world) {
                    runtime::with(|rt| rt.modules.stealth_tunnel.status = "Aiming to place XP ore".into());
                    return;
                }
                if bring_and_select(game, ore_slot) {
                    send_place_plan(game, plan);
                    runtime::with(|rt| {
                        rt.modules.stealth_tunnel.repair_ore_pos = Some(spot);
                        rt.modules.stealth_tunnel.aim_settled = false;
                        rt.modules.stealth_tunnel.status = "Placing carried XP ore for Mending".into();
                    });
                }
                return;
            }
            // No open cell beside the player (the tunnel's start): dig one out of the wall, queued for
            // sealing like any dug cell. Without one to dig, say so.
            if dig_repair_pocket(game, s, eye, feet, ns_pick.slot) {
                return;
            }
            restore_offhand_pickaxe(game);
            pause_with_notice(
                game,
                "repair_no_room",
                ::mors::core::lang::tr(
                    "Repair paused: no room beside you for the XP ore (no cell here can be dug out safely)",
                )
                .into_owned(),
                NoticeKind::Warn,
            );
            return;
        }
    }

    // 3) Natural nearby XP ore ONLY when strict_stealth is OFF (or player carries spare copy of that ore).
    if let Some(ref ns_pick) = non_silk
        && let Some((ore_pos, ore_name)) = find_nearest_natural_xp_ore(game, eye, feet)
    {
        let inv = inventory_counts(game);
        let can_restore = !s.strict_stealth || inv.get(&normalize_drop_to_block(&ore_name)).copied().unwrap_or(0) >= 1;
        if can_restore {
            let aim_pt = [f64::from(ore_pos[0]) + 0.5, f64::from(ore_pos[1]) + 0.5, f64::from(ore_pos[2]) + 0.5];
            if !rotate_camera_to(game, s, eye, aim_pt) {
                return;
            }
            if s.strict_stealth {
                let tick_now = runtime::with(|rt| rt.modules.stealth_tunnel.tick_counter);
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.backfill.record(ore_pos, ore_name.clone(), None, tick_now, false, 0);
                });
            }
            if bring_and_select(game, ns_pick.slot) {
                let mut done = runtime::with(|rt| rt.modules.stealth_tunnel.dig_progress.take());
                let _ = mors_dig::work(game, ore_pos, &mut done);
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.dig_progress = done;
                    rt.modules.stealth_tunnel.status = "Mending via nearby XP ore".into();
                });
            }
            return;
        }
    }

    // Before pausing repair, check if a carried shulker box holds XP bottles, XP ores, or a non-Silk pickaxe!
    if try_start_shulker(game, s, eye, feet, history, ShulkerPurpose::RestockRepair) {
        return;
    }

    // No safe stealth repair method available -> restore pickaxe & pause cleanly with explanation.
    restore_offhand_pickaxe(game);
    let reason = if non_silk.is_none() && find_carried_xp_ore(game).is_some() {
        ::mors::core::lang::tr("Repair paused: carry a non-Silk-Touch pickaxe to mine your XP ore").into_owned()
    } else {
        ::mors::core::lang::tr("Repair paused: need XP bottles or carried XP ore + non-Silk pickaxe").into_owned()
    };
    pause_with_notice(game, "repair_unavailable", reason, NoticeKind::Warn);
}

// -----------------------------------------------------------------------------
// Shulker Box Support (Zero-Trace Stash, Restock & Verified Pickup)
// -----------------------------------------------------------------------------

fn count_shulkers(game: &Game<'_>) -> usize {
    let main = (0..36).filter(|&i| game.stack_in(i).is_some_and(|s| is_shulker_item(&s.item))).count();
    let off = usize::from(game.offhand.as_ref().is_some_and(|s| is_shulker_item(&s.item)));
    main + off
}

/// Finds an empty 2x1 pocket cell adjacent to `feet` where a Shulker Box placed on the solid floor
/// (`face = 1`, UP) has open air directly above it (`y + 1`) so its lid opens cleanly.
fn find_shulker_spot(
    game: &Game<'_>,
    s: &st::Settings,
    eye: [f64; 3],
    feet: [i32; 3],
    history: &[[f64; 3]],
) -> Option<[i32; 3]> {
    let mut best: Option<(f64, [i32; 3])> = None;
    let crawl = s.crawl;
    let inv = if crawl { inventory_counts(game) } else { HashMap::new() };
    for dist in [1, 2] {
        for d in st::CARDINALS {
            let spot = [feet[0] + d[0] * dist, feet[1], feet[2] + d[2] * dist];
            let head = [spot[0], spot[1] + 1, spot[2]];
            let floor = [spot[0], spot[1] - 1, spot[2]];
            if !mors_build::open(game, spot) {
                continue;
            }
            // 1x1: a roof right over the spot is dug out when the box is set (and put back after), if
            // that is safe: rock that stays up, with no liquid by it.
            if !mors_build::open(game, head)
                && !(crawl
                    && matches!(
                        classify_cell(game, head, false, &inv, s.strict_stealth),
                        CellKind::Solid { falling: false, unrestorable: false, .. }
                    )
                    && !world_block_name(game, [head[0], head[1] + 1, head[2]])
                        .is_some_and(|n| is_falling_block(&n) || is_liquid_block(&n))
                    && !DIRS6.iter().any(|d| {
                        world_block_name(game, [head[0] + d[0], head[1] + d[1], head[2] + d[2]])
                            .is_some_and(|n| is_liquid_block(&n))
                    }))
            {
                continue;
            }
            if mors_build::open(game, floor) || uses_click(game, floor) {
                continue;
            }
            if st::overlaps_any_body(history, spot, crawling(game)) {
                continue;
            }
            let d2 = dist_sq_block(eye, spot);
            if d2 > 14.0 {
                continue;
            }
            if best.is_none_or(|(bd, _)| d2 < bd) {
                best = Some((d2, spot));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Peeks into carried shulker box item data (`ItemData::container`) to pick the exact right shulker
/// box before placing it!
fn find_matching_shulker(game: &Game<'_>, purpose: &ShulkerPurpose, min_durability: u32) -> Option<usize> {
    let items = game.items();
    let mut best: Option<(i32, usize)> = None;
    for slot in 0..36usize {
        let Some(stack) = game.stack_in(slot) else { continue };
        if !is_shulker_item(&stack.item) {
            continue;
        }
        let contents: &[(u8, horizon_items::items::ItemStack)] = stack.data().map_or(&[], |d| &d.container[..]);
        let score: Option<i32> = match purpose {
            ShulkerPurpose::StashOverflow => {
                if contents.len() < SHULKER_SLOTS {
                    // Prefer a shulker with free room (slight preference for partially filled stash boxes,
                    // then completely empty ones).
                    let free = (SHULKER_SLOTS - contents.len()) as i32;
                    let has_drops = contents.iter().any(|(_, it)| is_stash_drop_priority(&it.item));
                    Some(
                        free + if has_drops {
                            40
                        } else if contents.is_empty() {
                            20
                        } else {
                            0
                        },
                    )
                } else {
                    None
                }
            }
            ShulkerPurpose::RestockRepair => {
                let mut sc = 0i32;
                for (_, it) in contents {
                    if it.item.as_ref() == "minecraft:experience_bottle" {
                        sc += 100;
                    } else if is_xp_ore(&it.item) {
                        sc += 60;
                    } else if it.item.ends_with("_pickaxe") {
                        let max = horizon_items::durability::stack_max_damage(items, it);
                        let dur = if game.creative || max == 0 { u32::MAX } else { max.saturating_sub(it.damage) };
                        if dur > min_durability {
                            sc += 50;
                        }
                    }
                }
                (sc > 0).then_some(sc)
            }
            ShulkerPurpose::RestockBlock(wanted) => {
                let want_norm = normalize_drop_to_block(wanted);
                let count: u32 = contents
                    .iter()
                    .filter(|(_, it)| normalize_drop_to_block(&it.item) == want_norm)
                    .map(|(_, it)| it.count)
                    .sum();
                (count > 0).then_some(count as i32)
            }
        };
        if let Some(sc) = score
            && best.is_none_or(|(bs, _)| sc > bs)
        {
            best = Some((sc, slot));
        }
    }
    best.map(|(_, slot)| slot)
}

fn try_start_shulker(
    game: &Game<'_>,
    s: &st::Settings,
    eye: [f64; 3],
    feet: [i32; 3],
    history: &[[f64; 3]],
    purpose: ShulkerPurpose,
) -> bool {
    if !s.use_shulkers {
        return false;
    }
    let allowed = match purpose {
        ShulkerPurpose::StashOverflow => s.shulker_stash,
        ShulkerPurpose::RestockRepair | ShulkerPurpose::RestockBlock(_) => s.shulker_restock,
    };
    if !allowed {
        return false;
    }
    if runtime::with(|rt| rt.modules.stealth_tunnel.shulker.is_some() || rt.modules.stealth_tunnel.shulker_cooldown > 0)
    {
        return false;
    }
    let Some(shulker_slot) = find_matching_shulker(game, &purpose, s.min_durability) else {
        return false;
    };
    let Some(spot) = find_shulker_spot(game, s, eye, feet, history) else {
        return false;
    };
    let shulkers_before = count_shulkers(game);
    runtime::with(|rt| {
        let st = &mut rt.modules.stealth_tunnel;
        st.reset_motion();
        st.phase = Phase::Shulker;
        st.shulker = Some(ShulkerSession {
            purpose,
            stage: ShulkerStage::Place,
            spot,
            shulker_slot,
            shulkers_before,
            moved_any: false,
        });
        st.status = "Placing shulker box...".into();
    });
    true
}

fn pick_slot_to_stash(game: &Game<'_>, queued_blocks: &[String], min_free_slots: usize) -> Option<usize> {
    // 1) Always stash mining/Mending drops first (quartz, coal, flint, etc.).
    for i in 0..36usize {
        if let Some(st_i) = game.stack_in(i)
            && is_stash_drop_priority(&st_i.item)
            && !is_protected_from_stash(&st_i.item, queued_blocks)
        {
            return Some(i);
        }
    }
    // If we already freed plenty of empty slots, stop stashing normal blocks!
    if empty_slot_count(game) >= min_free_slots + 3 {
        return None;
    }
    // 2) Duplicate stacks (if carrying >= 2 stacks of the same unprotected block, stash one stack).
    let mut stack_counts: HashMap<&str, Vec<usize>> = HashMap::new();
    for i in 0..36usize {
        if let Some(st_i) = game.stack_in(i)
            && !is_protected_from_stash(&st_i.item, queued_blocks)
        {
            stack_counts.entry(st_i.item.as_ref()).or_default().push(i);
        }
    }
    if let Some((_, slots)) = stack_counts.into_iter().filter(|(_, v)| v.len() >= 2).max_by_key(|(_, v)| v.len()) {
        // Prefer stashing from main inventory (9..36) before hotbar.
        return slots.iter().copied().find(|&s| s >= 9).or_else(|| slots.last().copied());
    }
    // 3) If still below desired free slots, stash any unprotected non-queued stack from main inventory.
    if empty_slot_count(game) < min_free_slots + 2 {
        for i in (9..36usize).rev() {
            if let Some(st_i) = game.stack_in(i)
                && !is_protected_from_stash(&st_i.item, queued_blocks)
            {
                return Some(i);
            }
        }
    }
    None
}

fn handle_shulker(game: &mut Game<'_>, s: &st::Settings, eye: [f64; 3], player_pos: [f64; 3], tick_now: u64) {
    let Some(mut sess) = runtime::with(|rt| rt.modules.stealth_tunnel.shulker.clone()) else {
        return;
    };
    runtime::with(|rt| {
        rt.modules.stealth_tunnel.phase = Phase::Shulker;
        rt.modules.stealth_tunnel.keys = run::Keys::default();
    });

    let spot = sess.spot;
    let shulker_open = game.container.is_some()
        && game.remote.as_ref().is_some_and(|r| r.menu.as_ref().is_some_and(|(_, n)| n == "minecraft:shulker_box"));

    match sess.stage {
        ShulkerStage::Clear => {
            // The lid needs air over the box: the roof there is dug out, recorded to be put back.
            let head = [spot[0], spot[1] + 1, spot[2]];
            if mors_build::open(game, head) {
                sess.stage = ShulkerStage::Place;
                runtime::with(|rt| rt.modules.stealth_tunnel.shulker = Some(sess));
                return;
            }
            let picks = pick_candidates(game);
            let slot = match evaluate_tools(
                &picks,
                s.silk_touch,
                s.min_durability,
                s.auto_repair,
                s.repair_below,
                s.repair_to,
                false,
            ) {
                ToolAction::UseTool { slot } => Some(slot),
                _ => None,
            };
            let Some(slot) = slot else {
                // No pickaxe to cut with: the box goes without.
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.shulker = None;
                    rt.modules.stealth_tunnel.shulker_cooldown = 40;
                    rt.modules.stealth_tunnel.phase = Phase::Idle;
                });
                return;
            };
            let center = run::center(spot);
            let index = state(|t| run::locate(&t.trail, center, t.at));
            let cutter = Cutter { s, eye, seed: mors_seed::current_seed(), dim: dim_id(game), tick: tick_now };
            let inv = inventory_counts(game);
            let mut turned = false;
            runtime::with(|rt| rt.modules.stealth_tunnel.status = "Digging air over the shulker box".into());
            if matches!(break_cell(game, &cutter, head, [0, 0], index, slot, &inv, &mut turned), Cut::Reroute) {
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.shulker = None;
                    rt.modules.stealth_tunnel.shulker_cooldown = 40;
                    rt.modules.stealth_tunnel.phase = Phase::Idle;
                });
            }
        }
        ShulkerStage::Place => {
            let head = [spot[0], spot[1] + 1, spot[2]];
            if s.crawl && !mors_build::open(game, head) {
                sess.stage = ShulkerStage::Clear;
                runtime::with(|rt| rt.modules.stealth_tunnel.shulker = Some(sess));
                return;
            }
            let floor = [spot[0], spot[1] - 1, spot[2]];
            let hit_world = [f64::from(floor[0]) + 0.5, f64::from(floor[1]) + 1.0, f64::from(floor[2]) + 0.5];
            if !rotate_camera_to(game, s, eye, hit_world) {
                runtime::with(|rt| rt.modules.stealth_tunnel.status = "Aiming to place shulker box".into());
                return;
            }
            // Re-locate a valid shulker slot if it moved.
            let slot = if game.stack_in(sess.shulker_slot).is_some_and(|st_i| is_shulker_item(&st_i.item)) {
                sess.shulker_slot
            } else if let Some(found) = find_matching_shulker(game, &sess.purpose, s.min_durability) {
                sess.shulker_slot = found;
                found
            } else {
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.shulker = None;
                    rt.modules.stealth_tunnel.phase = Phase::Idle;
                });
                return;
            };
            if !bring_and_select(game, slot) {
                return;
            }
            let plan = PlacePlan { neighbor: floor, face: 1, cursor: [0.5, 1.0, 0.5], hit_world };
            send_place_plan(game, plan);
            sess.stage = ShulkerStage::WaitPlaced { sent_tick: tick_now };
            runtime::with(|rt| {
                rt.modules.stealth_tunnel.aim_settled = false;
                rt.modules.stealth_tunnel.shulker = Some(sess);
                rt.modules.stealth_tunnel.status = "Placing shulker box...".into();
            });
        }
        ShulkerStage::WaitPlaced { sent_tick } => {
            if world_block_name(game, spot).is_some_and(|n| is_shulker_item(&n)) {
                sess.stage = ShulkerStage::Open { attempts: 0, last_click: 0 };
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.shulker = Some(sess);
                    rt.modules.stealth_tunnel.status = "Opening shulker box...".into();
                });
            } else if tick_now.saturating_sub(sent_tick) >= 12 {
                // Placement did not happen -> abort cleanly if we still have all shulkers.
                if count_shulkers(game) >= sess.shulkers_before {
                    runtime::with(|rt| {
                        rt.modules.stealth_tunnel.shulker = None;
                        rt.modules.stealth_tunnel.shulker_cooldown = 40;
                        rt.modules.stealth_tunnel.phase = Phase::Idle;
                    });
                } else {
                    sess.stage = ShulkerStage::VerifyPickup { wait_ticks: 40 };
                    runtime::with(|rt| rt.modules.stealth_tunnel.shulker = Some(sess));
                }
            }
        }
        ShulkerStage::Open { attempts, last_click } => {
            if shulker_open {
                sess.stage = ShulkerStage::Transfer { cooldown: 2, moved: 0 };
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.shulker = Some(sess);
                    rt.modules.stealth_tunnel.status = "Transferring shulker items...".into();
                });
                return;
            }
            if !world_block_name(game, spot).is_some_and(|n| is_shulker_item(&n)) {
                sess.stage = ShulkerStage::VerifyPickup { wait_ticks: 40 };
                runtime::with(|rt| rt.modules.stealth_tunnel.shulker = Some(sess));
                return;
            }
            if attempts >= 6 {
                // Could not open (blocked lid?) -> always break & recover the shulker!
                sess.stage = ShulkerStage::Break;
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.shulker = Some(sess);
                    rt.modules.stealth_tunnel.status = "Recovering shulker box...".into();
                });
                return;
            }
            let aim_pt = [f64::from(spot[0]) + 0.5, f64::from(spot[1]) + 0.5, f64::from(spot[2]) + 0.5];
            if !rotate_camera_to(game, s, eye, aim_pt) {
                return;
            }
            if tick_now.saturating_sub(last_click) >= 6 {
                let seq = game.next_sequence();
                game.send(S::UseItemOn(play::UseItemOn {
                    hand: 0,
                    pos: spot,
                    face: 1,
                    cursor: [0.5, 0.5, 0.5],
                    inside: false,
                    world_border: false,
                    sequence: seq,
                }));
                game.swing_arm();
                sess.stage = ShulkerStage::Open { attempts: attempts + 1, last_click: tick_now };
                runtime::with(|rt| rt.modules.stealth_tunnel.shulker = Some(sess));
            }
        }
        ShulkerStage::Transfer { cooldown, moved } => {
            if !shulker_open {
                sess.stage = ShulkerStage::Break;
                runtime::with(|rt| rt.modules.stealth_tunnel.shulker = Some(sess));
                return;
            }
            if game.carried.is_some() {
                return;
            }
            if cooldown > 0 {
                sess.stage = ShulkerStage::Transfer { cooldown: cooldown - 1, moved };
                runtime::with(|rt| rt.modules.stealth_tunnel.shulker = Some(sess));
                return;
            }
            if moved >= 24 {
                sess.stage = ShulkerStage::Close { wait_ticks: 2 };
                runtime::with(|rt| rt.modules.stealth_tunnel.shulker = Some(sess));
                return;
            }

            let queued_blocks: Vec<String> = runtime::with(|rt| {
                rt.modules.stealth_tunnel.backfill.entries.iter().map(|e| e.expected_block.clone()).collect()
            });
            let shulker_has_space = (0..SHULKER_SLOTS).any(|i| game.slot_view(SHULKER_CONTAINER + i).is_none());
            let inv_empty = empty_slot_count(game);
            let mut did_move = false;

            match &sess.purpose {
                ShulkerPurpose::StashOverflow => {
                    if shulker_has_space && let Some(pslot) = pick_slot_to_stash(game, &queued_blocks, s.min_free_slots)
                    {
                        did_move = crate::game::mors_sort::tweak_click(game, pslot, 0, Input::QuickMove);
                    }
                }
                ShulkerPurpose::RestockRepair => {
                    // First stash any priority drops if inventory is tight!
                    if inv_empty <= 1
                        && shulker_has_space
                        && let Some(pslot) = pick_slot_to_stash(game, &queued_blocks, 1)
                    {
                        did_move = crate::game::mors_sort::tweak_click(game, pslot, 0, Input::QuickMove);
                    } else if inv_empty > 0 {
                        let inv_counts = inventory_counts(game);
                        let have_bottles = inv_counts.get("minecraft:experience_bottle").copied().unwrap_or(0);
                        let have_xp_ore: u32 = inv_counts.iter().filter(|(k, _)| is_xp_ore(k)).map(|(_, &v)| v).sum();
                        let picks = pick_candidates(game);
                        let need_non_silk = !picks.iter().any(|p| !p.silk_touch && p.durability > s.min_durability);
                        let need_any_pick = !picks.iter().any(|p| p.durability > s.min_durability);
                        let items = game.items();

                        let pull_idx = if s.use_xp_bottles && have_bottles < 16 {
                            (0..SHULKER_SLOTS).find(|&i| {
                                game.slot_view(SHULKER_CONTAINER + i)
                                    .is_some_and(|st_i| st_i.item.as_ref() == "minecraft:experience_bottle")
                            })
                        } else {
                            None
                        }
                        .or_else(|| {
                            if s.use_inventory_ores && have_xp_ore < 16 {
                                (0..SHULKER_SLOTS)
                                    .filter_map(|i| {
                                        let st_i = game.slot_view(SHULKER_CONTAINER + i)?;
                                        let prio = xp_ore_priority(&st_i.item)?;
                                        Some((prio, i))
                                    })
                                    .max_by_key(|(prio, _)| *prio)
                                    .map(|(_, i)| i)
                            } else {
                                None
                            }
                        })
                        .or_else(|| {
                            if need_non_silk || need_any_pick {
                                (0..SHULKER_SLOTS).find(|&i| {
                                    let Some(st_i) = game.slot_view(SHULKER_CONTAINER + i) else {
                                        return false;
                                    };
                                    if !st_i.item.ends_with("_pickaxe") {
                                        return false;
                                    }
                                    let max = horizon_items::durability::stack_max_damage(items, &st_i);
                                    let dur = if game.creative || max == 0 {
                                        u32::MAX
                                    } else {
                                        max.saturating_sub(st_i.damage)
                                    };
                                    dur > s.min_durability
                                        && (need_any_pick || st_i.enchantment_level("minecraft:silk_touch") == 0)
                                })
                            } else {
                                None
                            }
                        });

                        if let Some(cidx) = pull_idx {
                            did_move = crate::game::mors_sort::tweak_click(
                                game,
                                SHULKER_CONTAINER + cidx,
                                0,
                                Input::QuickMove,
                            );
                        }
                    }
                }
                ShulkerPurpose::RestockBlock(wanted) => {
                    let want_norm = normalize_drop_to_block(wanted);
                    if inv_empty == 0
                        && shulker_has_space
                        && let Some(pslot) = pick_slot_to_stash(game, &queued_blocks, 0)
                    {
                        did_move = crate::game::mors_sort::tweak_click(game, pslot, 0, Input::QuickMove);
                    } else if inv_empty > 0
                        && let Some(cidx) = (0..SHULKER_SLOTS).find(|&i| {
                            game.slot_view(SHULKER_CONTAINER + i)
                                .is_some_and(|st_i| normalize_drop_to_block(&st_i.item) == want_norm)
                        })
                    {
                        did_move =
                            crate::game::mors_sort::tweak_click(game, SHULKER_CONTAINER + cidx, 0, Input::QuickMove);
                    }
                }
            }

            if did_move {
                sess.moved_any = true;
                sess.stage = ShulkerStage::Transfer { cooldown: 2, moved: moved + 1 };
            } else {
                sess.stage = ShulkerStage::Close { wait_ticks: 2 };
            }
            runtime::with(|rt| rt.modules.stealth_tunnel.shulker = Some(sess));
        }
        ShulkerStage::Close { wait_ticks } => {
            if game.container.is_some() {
                game.close_container();
                game.set_screen(Screen::Playing);
                game.capture(true);
            }
            if wait_ticks > 0 {
                sess.stage = ShulkerStage::Close { wait_ticks: wait_ticks - 1 };
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.shulker = Some(sess);
                    rt.modules.stealth_tunnel.status = "Closing shulker box...".into();
                });
            } else {
                sess.stage = ShulkerStage::Break;
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.aim_settled = false;
                    rt.modules.stealth_tunnel.shulker = Some(sess);
                    rt.modules.stealth_tunnel.status = "Breaking shulker box...".into();
                });
            }
        }
        ShulkerStage::Break => {
            if mors_build::open(game, spot) {
                sess.stage = ShulkerStage::VerifyPickup { wait_ticks: 60 };
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.dig_progress = None;
                    rt.modules.stealth_tunnel.shulker = Some(sess);
                    rt.modules.stealth_tunnel.status = "Verifying shulker box pickup...".into();
                });
                return;
            }
            let aim_pt = [f64::from(spot[0]) + 0.5, f64::from(spot[1]) + 0.5, f64::from(spot[2]) + 0.5];
            if !rotate_camera_to(game, s, eye, aim_pt) {
                return;
            }
            if let Some(pick) = pick_candidates(game)
                .into_iter()
                .filter(|p| p.durability > 1)
                .max_by_key(|p| (p.efficiency, p.durability))
            {
                let _ = bring_and_select(game, pick.slot);
            }
            let mut done = runtime::with(|rt| rt.modules.stealth_tunnel.dig_progress.take());
            let _ = mors_dig::work(game, spot, &mut done);
            runtime::with(|rt| {
                rt.modules.stealth_tunnel.dig_progress = done;
                rt.modules.stealth_tunnel.status = "Breaking shulker box...".into();
            });
        }
        ShulkerStage::VerifyPickup { wait_ticks } => {
            if count_shulkers(game) >= sess.shulkers_before {
                let moved = sess.moved_any;
                runtime::with(|rt| {
                    let st = &mut rt.modules.stealth_tunnel;
                    st.shulker = None;
                    st.shulker_cooldown = if moved { 20 } else { 80 };
                    st.keys = run::Keys::default();
                    st.phase = Phase::Idle;
                    st.status = "Shulker box recovered".into();
                });
                return;
            }
            // Gently walk toward the dropped shulker item if it landed slightly away!
            if let Some(drop) = game.dropped.iter().find(|d| {
                is_shulker_item(&d.stack.item)
                    && dist_sq_block([d.position.x, d.position.y, d.position.z], spot) <= 16.0
            }) {
                let dx = drop.position.x - player_pos[0];
                let dz = drop.position.z - player_pos[2];
                if (dx * dx + dz * dz).sqrt() > 0.25 {
                    let yaw = (-dx.atan2(dz)).to_degrees() as f32;
                    let (ny, np, _) = step_angles(game.yaw, game.pitch, yaw, 25.0, s.turn_speed.max(30.0));
                    game.yaw = st::wrap_deg(ny);
                    game.pitch = np;
                    runtime::with(|rt| rt.modules.stealth_tunnel.keys.forward = true);
                }
            }
            if wait_ticks > 0 {
                sess.stage = ShulkerStage::VerifyPickup { wait_ticks: wait_ticks - 1 };
                runtime::with(|rt| {
                    rt.modules.stealth_tunnel.shulker = Some(sess);
                    rt.modules.stealth_tunnel.status = "Picking up shulker box...".into();
                });
            } else {
                // HARD LOSSLESS SAFETY: NEVER abandon a shulker box!
                runtime::with(|rt| rt.modules.stealth_tunnel.shulker = None);
                pause_with_notice(
                    game,
                    "shulker_not_picked",
                    ::mors::core::lang::trf(
                        "Stealth Tunnel paused: shulker box at {x} {y} {z} not picked up! Grab it before resuming.",
                        &[("x", &spot[0].to_string()), ("y", &spot[1].to_string()), ("z", &spot[2].to_string())],
                    ),
                    NoticeKind::Bad,
                );
            }
        }
    }
}

// -----------------------------------------------------------------------------
// Main Tick
// -----------------------------------------------------------------------------

/// How far off the aim a block may still be broken or placed, in degrees.
const AIM_TOLERANCE: f32 = 35.0;

/// What a tick of the run is made of, read once.
struct Run {
    s: st::Settings,
    eye: [f64; 3],
    feet: [i32; 3],
    pos: [f64; 3],
    history: Vec<[f64; 3]>,
    at: usize,
    target: Option<[i32; 3]>,
    locked_y: i32,
    dim: &'static str,
    seed: Option<i64>,
    tick: u64,
    /// The pickaxe to dig with; None while one has to be repaired or none will do.
    pick: Option<usize>,
    has_silk: bool,
    /// The Mending pickaxe that wants repair.
    repair: Option<usize>,
    low: bool,
    /// Crawling now (the swimming pose): the body is 0.6 high and the eyes are low.
    crawling: bool,
}

impl Run {
    /// Whether the body was in `pos` lately.
    fn body_in(&self, pos: [i32; 3]) -> bool {
        st::overlaps_any_body(&self.history, pos, self.crawling)
    }
}

/// Why a segment stops growing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum End {
    Length,
    Goal,
    Queue,
    Room,
    NoPath,
    Tool,
    WrapUp,
}

fn state<R>(f: impl FnOnce(&mut st::State) -> R) -> R {
    runtime::with(|rt| f(&mut rt.modules.stealth_tunnel))
}

fn at_goal(s: &st::Settings, goal: Option<[i32; 3]>, cell: [i32; 3]) -> bool {
    goal.is_some_and(|g| {
        (g[0] - cell[0]).abs() <= 1
            && (g[2] - cell[2]).abs() <= 1
            && (s.altitude != AltitudeMode::MatchTarget || (g[1] - cell[1]).abs() <= 1)
    })
}

/// Turns the camera toward `target` (only the first call of a tick turns) and says how far off
/// it still is, in degrees.
fn aim(game: &mut Game<'_>, s: &st::Settings, eye: [f64; 3], target: [f64; 3], turned: &mut bool) -> f32 {
    let (yaw, pitch) = aim_angles(eye, target);
    turn(game, s, yaw, pitch, turned)
}

fn turn(game: &mut Game<'_>, s: &st::Settings, yaw: f32, pitch: f32, turned: &mut bool) -> f32 {
    if !std::mem::replace(turned, true) {
        let max = match s.rotation {
            RotationMode::Smooth => s.turn_speed,
            RotationMode::Snap => 360.0,
        };
        let (ny, np, _) = step_angles(game.yaw, game.pitch, yaw, pitch, max);
        game.yaw = st::wrap_deg(ny);
        game.pitch = np;
    }
    let (dy, dp) = (st::wrap_deg(yaw - game.yaw), pitch - game.pitch);
    (dy * dy + dp * dp).sqrt()
}

/// Holds the keys that walk the trail toward index `goal`; `look` also turns the camera the
/// way walked, `stop` slows for the middle of the last block. True once there and standing.
fn steer(game: &mut Game<'_>, run: &Run, goal: usize, look: bool, stop: bool, turned: &mut bool) -> bool {
    let trail = state(|t| t.trail.clone());
    let at = run.at;
    let goal = goal.min(trail.len().saturating_sub(1));
    let Some(&here) = trail.get(at) else { return true };
    let mut to = run::waypoint(&trail, at, goal, run.pos);
    // Under a trapdoor set open against a wall the body keeps a little off that side: the panel is a
    // sixth of a block thick and the body has hardly any room to spare.
    if let Some(d) =
        state(|t| t.gate.as_ref().filter(|g| g.index == goal && g.stage == GateStage::Enter).and_then(|g| g.wall))
    {
        to[0] -= 0.1 * f64::from(DIRS6[d][0]);
        to[2] -= 0.1 * f64::from(DIRS6[d][2]);
    }
    if at == goal {
        // A block behind that the body still touches: a step further from it.
        let behind = state(|t| t.backfill.behind(at).iter().find(|e| run.body_in(e.pos)).map(|e| e.pos));
        if let Some(b) = behind {
            let c = run::center(here);
            to[0] = c[0] + f64::from((here[0] - b[0]).signum()) * 0.18;
            to[2] = c[2] + f64::from((here[2] - b[2]).signum()) * 0.18;
        }
    }
    let (dx, dz) = (to[0] - run.pos[0], to[2] - run.pos[2]);
    let dist = (dx * dx + dz * dz).sqrt();
    let next = if goal > at { at + 1 } else { at.saturating_sub(1) };
    // 1x1: an upright body cannot walk under a roof one block over its feet.
    if at != goal
        && let Some(&cell) = trail.get(next)
        && state(|t| t.gate.is_none())
        && gate_needed(game, run, here, next, cell)
    {
        let carried = trapdoors_carried(game);
        state(|t| {
            t.keys = run::Keys::default();
            t.gate = Some(Gate::new(next, at, cell, carried));
        });
        return false;
    }
    if look {
        let way = trail.get(next).map_or([0, 0], |n| [n[0] - here[0], n[2] - here[2]]);
        if way != [0, 0] {
            turn(game, &run.s, yaw_for_dir(way[0], way[1]), 12.0, turned);
        }
    }
    // While digging on there is no need to find the middle of the last block.
    if at == goal && dist < if stop { 0.14 } else { 0.4 } {
        state(|t| t.keys = run::Keys::default());
        return true;
    }
    let mut keys = run::keys_toward(game.yaw, dx, dz);
    let climb = here[1] > run.feet[1] || (at != goal && trail.get(next).is_some_and(|n| n[1] > run.feet[1]));
    keys.jump = climb;
    // Slow for the last of it, to stop in the middle of the block (never on a step still to
    // go down: sneaking holds the edge).
    keys.sneak = stop && at == goal && dist < 0.7 && here[1] == run.feet[1];
    keys.sprint = run.s.sprint && keys.forward && !keys.backward && at.abs_diff(goal) >= if stop { 2 } else { 1 };
    if run.crawling {
        // A crawl neither sprints nor jumps.
        keys.sprint = false;
        keys.sneak = false;
        keys.jump = keys.jump && climb;
    }
    state(|t| {
        // Caught on a corner: a jump gets over it.
        if t.still_ticks > 12 && !run.crawling {
            keys.jump = true;
        }
        t.keys = keys;
    });
    false
}

fn confirm_timeout(game: &Game<'_>) -> u64 {
    let ping = game
        .remote
        .as_ref()
        .and_then(|r| crate::game::remote::mors_watch::tab(game, r.profile))
        .map_or(0, |t| t.0.max(0) as u64);
    CONFIRM_TIMEOUT_TICKS.max(ping / 25 + 8)
}

/// The module went off: an unfinished stretch stays open, so say so.
fn leave(game: &mut Game<'_>) {
    if state(|t| t.repair_origin_slot.is_some()) {
        restore_offhand_pickaxe(game);
    }
    abandon_gate(game);
    runtime::with(|rt| {
        let left = rt.modules.stealth_tunnel.backfill.len();
        if left > 0 {
            rt.registry.notify(
                NoticeKind::Warn,
                ::mors::core::lang::trf(
                    "Stealth Tunnel off: {blocks} left unsealed",
                    &[("blocks", &::mors::core::lang::trn(left, "{n} block", "{n} blocks"))],
                ),
            );
        }
        rt.modules.stealth_tunnel.reset_all();
    });
}

/// Turns the module off with a last word.
fn finish(game: &mut Game<'_>, what: &str) {
    restore_offhand_pickaxe(game);
    abandon_gate(game);
    runtime::with(|rt| {
        let left = rt.modules.stealth_tunnel.backfill.len();
        rt.modules.stealth_tunnel.reset_all();
        if let Some(i) = rt.registry.index(st::ID) {
            rt.registry.set_on(i, false);
        }
        let what = ::mors::core::lang::tr(what);
        let msg = if left == 0 {
            ::mors::core::lang::trf("Stealth Tunnel {what}, all sealed", &[("what", &what)])
        } else {
            ::mors::core::lang::trf(
                "Stealth Tunnel {what}: {blocks} left open where you stand",
                &[("what", &what), ("blocks", &::mors::core::lang::trn(left, "{n} block", "{n} blocks"))],
            )
        };
        rt.registry.notify(NoticeKind::Good, msg);
    });
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    let enabled = runtime::with(|rt| rt.registry.is_on(st::ID));
    if !enabled {
        leave(game);
        return;
    }
    let in_shulker = state(|t| t.shulker.is_some());
    let screen_ok = game.playing() || (in_shulker && game.container.is_some());
    if !screen_ok || game.player.is_none() || game.title.is_some() {
        state(|t| t.reset_motion());
        return;
    }

    let settings = runtime::with(|rt| st::Settings::from(&rt.registry));
    let feet = mors_build::feet(game);
    let Some(eye) = game.eye_position() else { return };
    let player_pos = game.player.as_ref().map(|p| [p.position.x, p.position.y, p.position.z]).unwrap_or([0.0; 3]);
    let health = game.player.as_ref().map_or(20.0, |p| p.health.health());
    let dim = dim_id(game);
    let seed = mors_seed::current_seed();

    // Another dimension: nothing of this run is there.
    let tick_now = state(|t| {
        if t.last_dim.as_deref() != Some(dim) {
            let tick_counter = t.tick_counter;
            *t = st::State { tick_counter, last_dim: Some(dim.to_owned()), ..st::State::default() };
        }
        t.tick_counter += 1;
        t.shulker_cooldown = t.shulker_cooldown.saturating_sub(1);
        t.push_player_pos(player_pos);
        let moved = (player_pos[0] - t.last_pos[0]).abs() + (player_pos[2] - t.last_pos[2]).abs();
        let walking = t.keys.forward || t.keys.backward || t.keys.left || t.keys.right;
        t.still_ticks = if walking && moved < 0.02 { t.still_ticks + 1 } else { 0 };
        t.last_pos = player_pos;
        t.tick_counter
    });

    // If a Shulker Box session is active, finish placing/transferring/breaking/recovering it first!
    if in_shulker {
        handle_shulker(game, &settings, eye, player_pos, tick_now);
        return;
    }

    // If explicitly paused, stay stopped until user toggles module off/on or runs `.tunnel resume`.
    if state(|t| t.phase == Phase::Paused) {
        state(|t| t.reset_motion());
        // The pickaxe is still in the off hand when the swap back had to wait (a screen was open).
        restore_offhand_pickaxe(game);
        return;
    }

    // Safety: Pause immediately on taking damage (lava, fire, mob).
    if settings.pause_on_damage {
        let hurt = state(|t| t.last_health.replace(health).is_some_and(|p| health < p - 0.1));
        if hurt {
            pause_with_notice(
                game,
                "damage",
                ::mors::core::lang::trf(
                    "Stealth Tunnel paused: took damage (HP {hp})",
                    &[("hp", &format!("{health:.1}"))],
                ),
                NoticeKind::Bad,
            );
            return;
        }
    } else {
        state(|t| t.last_health = Some(health));
    }

    // Blocks the world shows as solid again are done (a block being dug is solid until it breaks,
    // and an XP ore put down for Mending only stands in the cell for a while).
    let (queued, digging, ore, trap) = state(|t| {
        let queued = t.backfill.entries.iter().map(|e| e.pos).collect::<Vec<_>>();
        (queued, t.dig_progress.map(|d| d.0), t.repair_ore_pos, t.gate.as_ref().map(|g| g.trap))
    });
    for p in queued {
        // (The trapdoor of the way down into the crawl stands in a cell of the tunnel too.)
        if Some(p) != digging && Some(p) != ore && Some(p) != trap && !mors_build::open(game, p) {
            state(|t| {
                // Never sent for: the dig did not take, so it was not dug.
                let untouched = t
                    .backfill
                    .entries
                    .iter()
                    .any(|e| e.pos == p && e.status == BackfillStatus::Pending && e.attempts == 0);
                if t.backfill.mark_confirmed(p) {
                    if untouched {
                        t.blocks_dug = t.blocks_dug.saturating_sub(1);
                    } else {
                        t.blocks_backfilled += 1;
                    }
                }
            });
        }
    }
    let timeout = confirm_timeout(game);
    state(|t| t.backfill.reset_stale_pending(tick_now, timeout));

    if let Some(refusal) = state(|t| t.backfill.refused(|p| mob_stands_in(game, p))) {
        let key = if refusal.by_mob { "backfill_mob" } else { "backfill_failed" };
        pause_with_notice(game, key, refusal.text(), NoticeKind::Bad);
        return;
    }

    // Async world-seed chunk prefetch & upgrade of unseeded backfill entries.
    if settings.use_seed
        && let Some(wseed) = seed
    {
        let dir = state(|t| t.straight_dir).unwrap_or_else(|| cardinal_from_yaw(game.yaw));
        ensure_seed_chunk(game, wseed, dim, feet[0] >> 4, feet[2] >> 4);
        ensure_seed_chunk(game, wseed, dim, (feet[0] + dir[0] * 16) >> 4, (feet[2] + dir[2] * 16) >> 4);
        let unseeded: Vec<[i32; 3]> =
            state(|t| t.backfill.entries.iter().filter(|e| !e.seeded).map(|e| e.pos).collect());
        let inv = if unseeded.is_empty() { HashMap::new() } else { inventory_counts(game) };
        for p in unseeded {
            let seen = state(|t| t.backfill.entries.iter().find(|e| e.pos == p).map(|e| e.expected_block.clone()));
            if let Some(seen) = seen
                && let Some((name, axis)) = seed_block_info(game, wseed, dim, p)
                && is_restorable_block(&name)
                && st::seed_overrides(&name, &seen, inv.contains_key(&name))
            {
                state(|t| t.backfill.record(p, name, axis, tick_now, true, 0));
            }
        }
    }

    // Lock starting altitude & straight direction on first tick (and re-lock if KeepY drifted >6 blocks e.g. teleport).
    let locked_y = state(|t| {
        let y = match settings.altitude {
            AltitudeMode::KeepY => {
                if t.locked_y.is_none_or(|ly| (ly - feet[1]).abs() > 6) {
                    t.locked_y = Some(feet[1]);
                }
                t.locked_y.unwrap_or(feet[1])
            }
            AltitudeMode::CustomY => {
                t.locked_y = Some(settings.custom_y);
                settings.custom_y
            }
            AltitudeMode::MatchTarget => {
                t.locked_y = Some(feet[1]);
                feet[1]
            }
        };
        if t.straight_dir.is_none() {
            let d = cardinal_from_yaw(game.yaw);
            t.straight_dir = Some(d);
            t.last_dir_idx = dir_index_from_vec(d);
        }
        y
    });

    // Resolve target destination.
    let (target, target_label): (Option<[i32; 3]>, String) = match settings.target_mode {
        TargetMode::Waypoint => {
            let wp = runtime::with(|rt| resolve_waypoint(&rt.modules.waypoints.book, &settings.waypoint, dim));
            if wp.is_none() {
                state(|t| {
                    t.reset_motion();
                    t.phase = Phase::Idle;
                    t.goal = None;
                    t.hud_target_label = "No waypoint".into();
                    t.hud_dist_blocks = None;
                    t.status = if settings.waypoint.is_empty() {
                        "Pick a waypoint in Settings or .tunnel wp".into()
                    } else {
                        format!("Waypoint '{}' unavailable in {}", settings.waypoint, short_dim(dim))
                    };
                });
                return;
            }
            (wp, settings.waypoint.clone())
        }
        TargetMode::Coords => {
            (Some(settings.target_coords), format!("{} {}", settings.target_coords[0], settings.target_coords[2]))
        }
        TargetMode::Straight => (None, "Straight".into()),
    };

    let dist_to_goal = target.map(|g| {
        let dx = f64::from(g[0] - feet[0]);
        let dz = f64::from(g[2] - feet[2]);
        if settings.altitude == AltitudeMode::MatchTarget {
            let dy = f64::from(g[1] - feet[1]);
            (dx * dx + dy * dy + dz * dz).sqrt()
        } else {
            (dx * dx + dz * dz).sqrt()
        }
    });
    state(|t| {
        t.goal =
            target.map(|g| if settings.altitude == AltitudeMode::MatchTarget { g } else { [g[0], locked_y, g[2]] });
        t.hud_target_label = target_label;
        t.hud_dist_blocks = dist_to_goal;
    });

    // Where the player is on the segment.
    let lost = state(|t| {
        if t.trail.is_empty() {
            t.new_segment(feet);
        }
        if run::off_trail(&t.trail, player_pos) > 5.0 {
            if !t.backfill.is_empty() {
                return true;
            }
            t.new_segment(feet);
        }
        t.at = run::locate(&t.trail, player_pos, t.at);
        t.hud_segment = (t.trail.len() - 1, settings.segment);
        false
    });
    if lost {
        pause_with_notice(
            game,
            "left_tunnel",
            ::mors::core::lang::tr(
                "Stealth Tunnel paused: you left the stretch with unsealed blocks (.tunnel clear to drop them)",
            )
            .into_owned(),
            NoticeKind::Warn,
        );
        return;
    }

    let history = state(|t| t.player_history.clone());
    let at = state(|t| t.at);
    let mut run = Run {
        s: settings,
        eye,
        feet,
        pos: player_pos,
        history,
        at,
        target,
        locked_y,
        dim,
        seed,
        tick: tick_now,
        pick: None,
        has_silk: false,
        repair: None,
        low: false,
        crawling: crawling(game),
    };

    // Check if offhand Mending pickaxe finished repairing -> restore before evaluating tools.
    let was_repairing = state(|t| t.repairing);
    if let Some(off) = game.offhand.as_ref()
        && off.item.ends_with("_pickaxe")
        && was_repairing
    {
        let max = horizon_items::durability::stack_max_damage(game.items(), off);
        let dur = if game.creative || max == 0 { u32::MAX } else { max.saturating_sub(off.damage) };
        state(|t| t.hud_tool_dur = Some((dur, max)));
        if dur >= run.s.repair_to && !repair_ore_standing(game) {
            restore_offhand_pickaxe(game);
            state(|t| {
                t.repairing = false;
                t.repair_ore_pos = None;
                t.phase = Phase::Idle;
            });
            return;
        }
        if off.enchantment_level("minecraft:mending") > 0 {
            handle_repair(game, &run.s, eye, feet, &run.history, 0);
            return;
        }
    }

    let picks = pick_candidates(game);
    let action = evaluate_tools(
        &picks,
        run.s.silk_touch,
        run.s.min_durability,
        run.s.auto_repair,
        run.s.repair_below,
        run.s.repair_to,
        was_repairing,
    );
    match action {
        ToolAction::StartRepair { damaged_slot } | ToolAction::ContinueRepair { damaged_slot } => {
            run.repair = Some(damaged_slot);
        }
        ToolAction::StopLowDurability => run.low = true,
        ToolAction::UseTool { slot } => {
            if let Some(p) = picks.iter().find(|c| c.slot == slot) {
                state(|t| t.hud_tool_dur = Some((p.durability, p.max_durability)));
                run.has_silk = p.silk_touch;
            }
            restore_offhand_pickaxe(game);
            state(|t| {
                t.repairing = false;
                t.repair_ore_pos = None;
            });
            run.pick = Some(slot);
        }
    }

    if run.s.crawl && handle_gate(game, &run) {
        return;
    }

    match state(|t| t.stage) {
        Stage::Dig => dig_stage(game, &run),
        Stage::Return => return_stage(game, &run),
        Stage::Seal => seal_stage(game, &run),
    }
}

/// Digs on ahead of the trail and walks after it.
fn dig_stage(game: &mut Game<'_>, run: &Run) {
    let (len, last, full, wrap_up) =
        state(|t| (t.trail.len(), *t.trail.last().unwrap_or(&run.feet), t.backfill.is_full(), t.wrap_up));

    // A block back on the walked stretch: a claim or protection, or a falling block. Dig again
    // from before it.
    let shut = {
        let trail = state(|t| t.trail.clone());
        (run.at + 1..trail.len()).find(|&i| {
            let c = trail[i];
            !mors_build::open(game, c) || (!run.s.crawl && !mors_build::open(game, [c[0], c[1] + 1, c[2]]))
        })
    };
    if let Some(i) = shut {
        let refused = state(|t| {
            t.trail.truncate(i);
            t.path.clear();
            t.refused = if t.refused.0 == i { (i, t.refused.1 + 1) } else { (i, 1) };
            t.refused.1
        });
        if refused > 4 {
            pause_with_notice(
                game,
                "refused",
                ::mors::core::lang::tr(
                    "Stealth Tunnel paused: the server keeps putting the block back (a claim or spawn protection?)",
                )
                .into_owned(),
                NoticeKind::Warn,
            );
        }
        return;
    }

    let mut turned = false;
    let mut end = if wrap_up {
        Some(End::WrapUp)
    } else if at_goal(&run.s, run.target, last) {
        Some(End::Goal)
    } else if len > run.s.segment {
        Some(End::Length)
    } else if full {
        Some(End::Queue)
    } else if run.pick.is_none() {
        Some(End::Tool)
    } else {
        None
    };
    if end.is_none() {
        match dig_ahead(game, run, &mut turned) {
            Ok(end_now) => end = end_now,
            Err(()) => return,
        }
    }

    let goal = state(|t| t.trail.len()) - 1;
    let look = !turned;
    steer(game, run, goal, look, end.is_some(), &mut turned);
    state(|t| {
        t.phase = Phase::Digging;
        t.status = format!("Tunneling at Y={}, {} of {}", run.locked_y, t.trail.len() - 1, run.s.segment);
    });
    let Some(end) = end else { return };
    if run.at != goal {
        return;
    }

    // Out of room with the tunnel behind still open: put the spoils in a shulker and go on.
    if end == End::Room
        && try_start_shulker(game, &run.s, run.eye, run.feet, &run.history, ShulkerPurpose::StashOverflow)
    {
        state(|t| t.room = None);
        return;
    }
    if state(|t| t.trail.len()) > 1 {
        state(|t| {
            t.stage = Stage::Return;
            t.keys = run::Keys::default();
        });
        return;
    }

    // Nothing was dug this time: what stopped it is what to do now.
    match end {
        // The column a repair kept open is sealed before the tunnel ends.
        End::Goal | End::WrapUp if state(|t| !t.backfill.left_open(0, run.feet).is_empty()) => {
            state(|t| t.stage = Stage::Seal)
        }
        End::Goal => finish(game, "reached the destination"),
        End::WrapUp => finish(game, "stopped"),
        End::Room => pause_with_notice(
            game,
            "inv_full",
            ::mors::core::lang::tr(
                "Stealth Tunnel paused: inventory nearly full (free a slot so drops aren't left behind)",
            )
            .into_owned(),
            NoticeKind::Warn,
        ),
        End::Tool => {
            state(|t| t.keys = run::Keys::default());
            if let Some(slot) = run.repair {
                state(|t| {
                    t.repairing = true;
                });
                runtime::with(|rt| {
                    if rt.modules.stealth_tunnel.notified_key != "repairing" {
                        rt.modules.stealth_tunnel.notified_key = "repairing".into();
                        rt.registry.notify(
                            NoticeKind::Warn,
                            ::mors::core::lang::tr("Stealth Tunnel: repairing Mending pickaxe").into_owned(),
                        );
                    }
                });
                handle_repair(game, &run.s, run.eye, run.feet, &run.history, slot);
            } else if run.low
                && !try_start_shulker(game, &run.s, run.eye, run.feet, &run.history, ShulkerPurpose::RestockRepair)
            {
                pause_with_notice(
                    game,
                    "low_durability",
                    ::mors::core::lang::tr("Stealth Tunnel paused: no pickaxe above Min durability").into_owned(),
                    NoticeKind::Warn,
                );
            }
        }
        End::NoPath => {
            let dir = state(|t| t.straight_dir).unwrap_or([1, 0, 0]);
            let ahead_unloaded = game
                .world
                .chunks
                .get_chunk((run.feet[0] + dir[0] * 16) >> 4, (run.feet[2] + dir[2] * 16) >> 4)
                .is_none();
            if ahead_unloaded {
                state(|t| {
                    t.reset_motion();
                    t.status = "Waiting for chunks ahead to load...".into();
                });
            } else {
                pause_with_notice(
                    game,
                    "blocked_path",
                    ::mors::core::lang::tr(
                        "Stealth Tunnel paused: no safe path around lava/bedrock/caves at this altitude",
                    )
                    .into_owned(),
                    NoticeKind::Warn,
                );
            }
        }
        // Only open cells left from before fill the queue: seal them.
        End::Queue | End::Length => state(|t| t.stage = Stage::Seal),
    }
}

/// Breaks what is in reach past the end of the trail, as many blocks as a tick takes, and
/// lengthens the trail by each step that is open. `Err` when the tick is spent on something
/// else.
fn dig_ahead(game: &mut Game<'_>, run: &Run, turned: &mut bool) -> Result<Option<End>, ()> {
    let Some(pick_slot) = run.pick else { return Ok(Some(End::Tool)) };
    let inv = inventory_counts(game);
    let mut broken = 0;
    let mut planned = false;
    // Room left for what the next blocks drop. Counted once a stretch: counted again, drops
    // already picked up would hand the slot kept free back as room.
    if state(|t| t.room.is_none() || t.trail.len() <= 1) {
        let room = run::Room::new(
            (0..36).filter_map(|i| game.stack_in(i)).map(|s| (s.item.as_ref(), s.count)),
            empty_slot_count(game),
            run.s.min_free_slots,
        );
        state(|t| t.room = Some(room));
    }
    for _ in 0..16 {
        let (from, len, full) = state(|t| (*t.trail.last().unwrap_or(&run.feet), t.trail.len(), t.backfill.is_full()));
        if len > run.s.segment {
            return Ok(Some(End::Length));
        }
        if at_goal(&run.s, run.target, from) {
            return Ok(Some(End::Goal));
        }
        if full {
            return Ok(Some(End::Queue));
        }

        let mut own: HashSet<[i32; 3]> = state(|t| t.backfill.entries.iter().map(|e| e.pos).collect());
        own.insert(from);
        if !run.s.crawl {
            own.insert([from[0], from[1] + 1, from[2]]);
        }
        if !planned {
            planned = true;
            state(|t| t.ticks_since_replan += 1);
            let stale = state(|t| {
                t.ticks_since_replan >= 40
                    || t.path.first().is_none_or(|p| {
                        (p[0] - from[0]).abs() + (p[2] - from[2]).abs() != 1 || (p[1] - from[1]).abs() > 1
                    })
            });
            if stale || upcoming_path_invalid(game, &run.s, run.has_silk, &inv, &own) {
                plan(game, run, from, &own, &inv);
            }
        }
        let Some(next) = state(|t| t.path.first().copied()) else {
            return Ok(Some(End::NoPath));
        };
        if (next[0] - from[0]).abs() + (next[2] - from[2]).abs() != 1 || st::doubles_back(&state(|t| t.walked()), next)
        {
            state(|t| t.path.clear());
            planned = false;
            continue;
        }

        let step_cells = st::step_cells(run.s.crawl, from, next);
        let closed: Vec<[i32; 3]> = step_cells.iter().copied().filter(|&p| !mors_build::open(game, p)).collect();
        if closed.is_empty() {
            state(|t| {
                let index = t.trail.len();
                t.trail.push(next);
                t.path.remove(0);
                t.last_dir_idx = dir_index_from_vec([next[0] - from[0], 0, next[2] - from[2]]);
                for &p in &step_cells {
                    t.backfill.keep_open(p, index);
                }
                t.hud_segment.0 = index;
            });
            continue;
        }

        // Emergency liquid plug ONLY when strict_stealth is OFF and plug_liquids is ON.
        if run.s.plug_liquids && plug(game, run, &closed, turned) {
            return Err(());
        }

        // The whole step must fit in the inventory, so no drop stays in a wall.
        let mut probe = state(|t| t.room.clone()).unwrap_or_default();
        let fits =
            closed.iter().all(|&p| world_block_name(game, p).is_none_or(|n| probe.take(&normalize_drop_to_block(&n))));
        if run.s.min_free_slots > 0 && !fits {
            return Ok(Some(End::Room));
        }

        let dp = closed[0];
        if broken >= run.s.dig_rate || dist_sq_block(run.eye, dp) > DIG_REACH_SQ {
            break;
        }
        let way = [next[0] - from[0], next[2] - from[2]];
        let index = state(|t| t.trail.len());
        match break_cell(game, &run.cutter(), dp, way, index, pick_slot, &inv, turned) {
            Cut::Broke(name) => {
                broken += 1;
                let drop = normalize_drop_to_block(&name);
                state(|t| t.room.as_mut().map(|r| r.take(&drop)));
            }
            Cut::Busy => break,
            Cut::Reroute => {
                state(|t| t.path.clear());
                break;
            }
        }
    }
    Ok(None)
}

/// What breaking a cell needs to know of the run.
struct Cutter<'a> {
    s: &'a st::Settings,
    eye: [f64; 3],
    seed: Option<i64>,
    dim: &'static str,
    tick: u64,
}

impl Run {
    fn cutter(&self) -> Cutter<'_> {
        Cutter { s: &self.s, eye: self.eye, seed: self.seed, dim: self.dim, tick: self.tick }
    }
}

/// What came of a go at breaking a cell.
enum Cut {
    /// Broken: the block that was there.
    Broke(String),
    /// Not yet: aiming, a slow block, a tool on the way.
    Busy,
    /// The way is not to be dug after all: it is planned again.
    Reroute,
}

/// Breaks the cell `dp` (a block of the way, or a cell the way needs open): recorded for sealing
/// first, as the exact block (or the seed's) that was there, at trail index `index`. `way` is the
/// direction the aim leans from.
#[allow(clippy::too_many_arguments)]
fn break_cell(
    game: &mut Game<'_>,
    c: &Cutter<'_>,
    dp: [i32; 3],
    way: [i32; 2],
    index: usize,
    pick_slot: usize,
    inv: &HashMap<String, u32>,
    turned: &mut bool,
) -> Cut {
    if c.s.avoid_liquids
        && DIRS6.iter().any(|d| {
            world_block_name(game, [dp[0] + d[0], dp[1] + d[1], dp[2] + d[2]]).is_some_and(|n| is_liquid_block(&n))
        })
    {
        state(|t| t.status = "Lava detected ahead, rerouting...".into());
        return Cut::Reroute;
    }
    let Some((name, axis)) = world_block_info(game, dp) else { return Cut::Busy };

    // Aim at the near face of the block.
    let aim_pt = [
        f64::from(dp[0]) + 0.5 - f64::from(way[0]) * 0.35,
        f64::from(dp[1]) + 0.5,
        f64::from(dp[2]) + 0.5 - f64::from(way[1]) * 0.35,
    ];
    if aim(game, c.s, c.eye, aim_pt, turned) > AIM_TOLERANCE {
        return Cut::Busy;
    }
    // A shovel for soul sand, gravel and dirt.
    let slot = if is_shovel_block(&name) {
        best_shovel_slot(game, c.s.silk_touch, c.s.min_durability).unwrap_or(pick_slot)
    } else {
        pick_slot
    };
    if !bring_and_select(game, slot) {
        return Cut::Busy;
    }

    // Record the exact original (or seed) block BEFORE breaking it.
    if is_restorable_block(&name) {
        let (expected, axis, seeded) = match c.seed {
            Some(wseed) if c.s.use_seed => match seed_block_info(game, wseed, c.dim, dp) {
                Some((n, a)) if is_restorable_block(&n) && st::seed_overrides(&n, &name, inv.contains_key(&n)) => {
                    (n, a.or(axis), true)
                }
                _ => (name.clone(), axis, false),
            },
            _ => (name.clone(), axis, false),
        };
        state(|t| {
            if t.backfill.record(dp, expected, axis, c.tick, seeded, index) {
                t.blocks_dug += 1;
            }
        });
    }

    let mut done = state(|t| t.dig_progress.take());
    let broke = mors_dig::work(game, dp, &mut done);
    state(|t| t.dig_progress = done);
    match broke {
        Some(true) => Cut::Broke(name),
        Some(false) => Cut::Busy,
        None => Cut::Reroute,
    }
}

fn plan(game: &Game<'_>, run: &Run, from: [i32; 3], own: &HashSet<[i32; 3]>, inv: &HashMap<String, u32>) {
    let goal = run.target.unwrap_or_else(|| {
        let dir = state(|t| t.straight_dir).unwrap_or([1, 0, 0]);
        [from[0] + dir[0] * 48, run.locked_y, from[2] + dir[2] * 48]
    });
    let (min_y, max_y) = if run.dim == NETHER { (5, 125) } else { (-60, 318) };
    let cfg = PlanConfig {
        crawl: run.s.crawl,
        locked_y: run.locked_y,
        match_target_y: run.s.altitude == AltitudeMode::MatchTarget,
        vertical_detour: run.s.vertical_detour,
        strict_stealth: run.s.strict_stealth,
        avoid_liquids: run.s.avoid_liquids,
        avoid_caves: run.s.avoid_caves,
        avoid_falling: run.s.avoid_falling,
        min_y,
        max_y,
        horizon: 24,
        max_expansions: 3500,
    };
    let start_dir = state(|t| t.last_dir_idx);
    let walked = state(|t| t.walked());
    let planned = plan_corridor(from, start_dir, goal, own, &walked, &cfg, |p| {
        classify_cell(game, p, run.has_silk, inv, run.s.strict_stealth)
    });
    state(|t| {
        t.path = planned.steps;
        t.hazards = planned.hazards;
        t.ticks_since_replan = 0;
    });
}

/// Seals liquid showing beside a block about to be broken (only without strict stealth).
fn plug(game: &mut Game<'_>, run: &Run, cells: &[[i32; 3]], turned: &mut bool) -> bool {
    for &dp in cells {
        for d in DIRS6 {
            let lp = [dp[0] + d[0], dp[1] + d[1], dp[2] + d[2]];
            if world_block_name(game, lp).is_some_and(|n| is_liquid_block(&n))
                && dist_sq_block(run.eye, lp) <= 20.0
                && let Some(plan) = find_visible_place_face(game, run.eye, lp, None, 0)
                && let Some(slot) = find_block_slot(game, &run.s.fallback_block, false, &run.s.fallback_block)
            {
                if aim(game, &run.s, run.eye, plan.hit_world, turned) <= AIM_TOLERANCE && bring_and_select(game, slot) {
                    send_place_plan(game, plan);
                }
                state(|t| {
                    t.keys = run::Keys::default();
                    t.status = "Emergency sealing liquid".into();
                });
                return true;
            }
        }
    }
    false
}

/// Runs back until the farthest open block is in reach again.
fn return_stage(game: &mut Game<'_>, run: &Run) {
    // Cells with a drop still lying in them: the first pass may have been by before it could be
    // picked up.
    let lying: HashSet<[i32; 3]> =
        game.dropped.iter().map(|d| [d.position.x, d.position.y, d.position.z].map(|v| v.floor() as i32)).collect();
    let done = state(|t| {
        let Some(first) = t.backfill.first_step() else { return true };
        let drop = t.backfill.entries.iter().filter(|e| lying.contains(&e.pos)).map(|e| e.step).min();
        let in_reach = t.backfill.farthest_behind(run.at, run.eye) <= HOLD_REACH;
        run::run_back_done(run.at, first, in_reach, drop)
    });
    if done {
        state(|t| {
            t.stage = Stage::Seal;
            t.keys = run::Keys::default();
        });
        return;
    }
    let mut turned = false;
    steer(game, run, 0, true, true, &mut turned);
    state(|t| {
        t.phase = Phase::Returning;
        t.status = "Running back to seal".into();
    });
}

/// Walks on through the stretch, looking back and putting each block where it was.
fn seal_stage(game: &mut Game<'_>, run: &Run) {
    let (last, ending) = state(|t| {
        let last = t.trail.len() - 1;
        (last, t.wrap_up || at_goal(&run.s, run.target, t.trail[last]))
    });
    // Repair by XP ore needs an open cell beside the player: the column just behind stays, unless
    // the tunnel ends here and nothing would come back for it.
    let pocket = (!ending && run.repair.is_some() && run.s.use_inventory_ores).then(|| last.saturating_sub(1));
    let behind: Vec<st::BackfillEntry> = state(|t| {
        let open =
            if ending && run.at == last { t.backfill.left_open(run.at, run.feet) } else { t.backfill.behind(run.at) };
        let trap = t.gate.as_ref().map(|g| g.trap);
        open.into_iter()
            .filter(|e| !(run.at == last && Some(e.step) == pocket) && Some(e.pos) != trap)
            .cloned()
            .collect()
    });
    state(|t| {
        t.phase = Phase::Sealing;
        t.dig_progress = None;
        t.status = format!("Sealing, {} blocks to go", t.backfill.len());
    });

    if run.at == last && behind.is_empty() {
        let (end, wrap_up) = state(|t| (*t.trail.last().unwrap_or(&run.feet), t.wrap_up));
        if wrap_up {
            finish(game, "stopped");
        } else if at_goal(&run.s, run.target, end) {
            finish(game, "reached the destination");
        } else {
            state(|t| {
                t.new_segment(run.feet);
                t.keys = run::Keys::default();
            });
        }
        return;
    }

    let mut turned = false;
    let budget = if run.s.place_delay == 0 { 2 } else { 1 };
    let waiting = state(|t| {
        let w = t.place_wait > 0;
        t.place_wait = t.place_wait.saturating_sub(1);
        w
    });
    let mut placed = 0;
    let mut missing: Option<st::BackfillEntry> = None;
    let mut unplaceable: Option<[i32; 3]> = None;
    // Oldest first, and never ahead of one that cannot go in yet: a newer block would hide it.
    // One step past the oldest unconfirmed is as far ahead as the server's answer is not waited for.
    let lowest = behind.first().map_or(0, |e| e.step);
    let ready: Vec<st::BackfillEntry> = behind
        .iter()
        .take_while(|e| {
            e.step <= lowest + 1
                && (e.status != BackfillStatus::Pending
                    || (dist_sq_block(run.eye, e.pos) <= BACKFILL_REACH * BACKFILL_REACH && !run.body_in(e.pos)))
        })
        .filter(|e| e.status == BackfillStatus::Pending)
        .cloned()
        .collect();
    let mut mob_in_way: Option<[i32; 3]> = None;
    for e in &ready {
        if placed >= budget {
            break;
        }
        // The server does not put a block into a mob: wait for it to walk out of the cell.
        if mob_stands_in(game, e.pos) {
            state(|t| t.backfill.wait_for_mob(e.pos));
            mob_in_way.get_or_insert(e.pos);
            continue;
        }
        state(|t| t.backfill.mob_left(e.pos));
        let Some(slot) = find_block_slot(game, &e.expected_block, run.s.strict_stealth, &run.s.fallback_block) else {
            missing.get_or_insert_with(|| e.clone());
            continue;
        };
        let Some(plan) = find_visible_place_face(game, run.eye, e.pos, e.expected_axis.as_deref(), e.attempts) else {
            unplaceable.get_or_insert(e.pos);
            continue;
        };
        if aim(game, &run.s, run.eye, plan.hit_world, &mut turned) > AIM_TOLERANCE || waiting {
            break;
        }
        if !bring_and_select(game, slot) {
            break;
        }
        send_place_plan(game, plan);
        state(|t| t.backfill.mark_sent(e.pos, run.tick));
        placed += 1;
    }
    if placed > 0 {
        state(|t| {
            t.place_wait = run.s.place_delay.saturating_sub(1);
            t.missing_ticks = 0;
        });
    }

    if let Some(p) = mob_in_way
        && placed == 0
    {
        state(|t| t.status = format!("Waiting for a mob to leave {} {} {}", p[0], p[1], p[2]));
    }

    // Keep looking back when there is nothing to aim at.
    if !turned && run.at > 0 {
        let trail = state(|t| t.trail.clone());
        let (here, back) = (trail[run.at], trail[run.at - 1]);
        if here[0] != back[0] || here[2] != back[2] {
            let yaw = yaw_for_dir(back[0] - here[0], back[2] - here[2]);
            turn(game, &run.s, yaw, 30.0, &mut turned);
        }
    }

    // Nothing at hand to put back: pick it up, fetch it from a shulker, or stop.
    if placed == 0
        && let Some(e) = missing
    {
        fetch(game, run, &e);
        return;
    }
    if placed == 0
        && run.at == last
        && let Some(p) = unplaceable
        && state(|t| {
            t.missing_ticks += 1;
            t.missing_ticks > 60
        })
    {
        pause_with_notice(
            game,
            "no_place_face",
            ::mors::core::lang::trf(
                "Stealth Tunnel paused: no face to seal {x} {y} {z} against",
                &[("x", &p[0].to_string()), ("y", &p[1].to_string()), ("z", &p[2].to_string())],
            ),
            NoticeKind::Warn,
        );
        return;
    }

    let far = behind.iter().map(|e| dist_sq_block(run.eye, e.pos)).fold(0.0, f64::max).sqrt();
    // A block still to be placed that fell out of reach: back for it.
    let lost = behind
        .iter()
        .filter(|e| {
            e.status == BackfillStatus::Pending && dist_sq_block(run.eye, e.pos) > BACKFILL_REACH * BACKFILL_REACH
        })
        .map(|e| e.step)
        .min();
    if let Some(first) = lost {
        steer(game, run, first + 2, false, true, &mut turned);
        if state(|t| t.still_ticks > 60) {
            pause_with_notice(
                game,
                "cant_reach",
                ::mors::core::lang::tr(
                    "Stealth Tunnel paused: can't get back to an unsealed block (.tunnel clear to drop them)",
                )
                .into_owned(),
                NoticeKind::Warn,
            );
        }
    } else if far <= HOLD_REACH {
        steer(game, run, last, false, true, &mut turned);
    } else {
        state(|t| t.keys = run::Keys::default());
    }
}

/// The block to seal with is not in the inventory.
fn fetch(game: &mut Game<'_>, run: &Run, e: &st::BackfillEntry) {
    let want = normalize_drop_to_block(&e.expected_block);
    let waited = state(|t| {
        t.missing_ticks += 1;
        t.missing_ticks
    });
    // Its drop may still lie about: walk to it.
    let drop = game
        .dropped
        .iter()
        .filter(|d| d.stack.item.as_ref() == want)
        .map(|d| [d.position.x, d.position.y, d.position.z])
        .find(|p| (p[0] - run.pos[0]).abs() + (p[2] - run.pos[2]).abs() <= 12.0);
    if let Some(p) = drop
        && waited <= 80
    {
        let trail = state(|t| t.trail.clone());
        let to = run::locate(&trail, p, run.at);
        let mut turned = false;
        steer(game, run, to, false, true, &mut turned);
        state(|t| {
            t.phase = Phase::Collecting;
            t.status = format!("Picking up {} to seal with", want.trim_start_matches("minecraft:"));
        });
        return;
    }
    state(|t| t.keys = run::Keys::default());
    if waited <= 30 {
        return;
    }
    if try_start_shulker(game, &run.s, run.eye, run.feet, &run.history, ShulkerPurpose::RestockBlock(want.clone())) {
        return;
    }
    // Strict stealth: NEVER substitute a wrong block or walk away.
    pause_with_notice(
        game,
        "missing_block",
        ::mors::core::lang::trf(
            "Stealth Tunnel paused: missing {block} to seal {x} {y} {z}",
            &[
                ("block", want.trim_start_matches("minecraft:")),
                ("x", &e.pos[0].to_string()),
                ("y", &e.pos[1].to_string()),
                ("z", &e.pos[2].to_string()),
            ],
        ),
        NoticeKind::Warn,
    );
}

/// Validates the next 6 planned steps so newly loaded chunks revealing lava/bedrock trigger instant replan.
fn upcoming_path_invalid(
    game: &Game<'_>,
    s: &st::Settings,
    has_silk: bool,
    inv: &HashMap<String, u32>,
    own_cells: &HashSet<[i32; 3]>,
) -> bool {
    let steps: Vec<[i32; 3]> = runtime::with(|rt| rt.modules.stealth_tunnel.path.iter().take(6).copied().collect());
    for p in steps {
        let head = [p[0], p[1] + 1, p[2]];
        let floor = [p[0], p[1] - 1, p[2]];
        let ceil = [p[0], p[1] + 2, p[2]];
        if s.crawl {
            // The feet cell is dug, under a roof that must stay solid and hold.
            let kinds = [p, head].map(|c| classify_cell(game, c, has_silk, inv, s.strict_stealth));
            let floor_bad = matches!(
                classify_cell(game, floor, has_silk, inv, s.strict_stealth),
                CellKind::Air | CellKind::Liquid | CellKind::Unloaded
            );
            let feet_bad = match kinds[0] {
                CellKind::Unloaded | CellKind::Unbreakable | CellKind::Liquid => true,
                CellKind::Air => s.avoid_caves && !own_cells.contains(&p),
                CellKind::Solid { unrestorable, .. } => unrestorable && s.strict_stealth,
            };
            let roof_bad = match kinds[1] {
                CellKind::Unloaded | CellKind::Liquid | CellKind::Solid { falling: true, .. } => true,
                CellKind::Air => !own_cells.contains(&head),
                _ => false,
            };
            let liquid_near = s.avoid_liquids
                && DIRS6.iter().any(|d| {
                    let nb = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
                    matches!(classify_cell(game, nb, has_silk, inv, s.strict_stealth), CellKind::Liquid)
                });
            if floor_bad || feet_bad || roof_bad || liquid_near {
                return true;
            }
            continue;
        }
        if matches!(
            classify_cell(game, floor, has_silk, inv, s.strict_stealth),
            CellKind::Air | CellKind::Liquid | CellKind::Unloaded
        ) {
            return true;
        }
        if s.avoid_falling
            && matches!(
                classify_cell(game, ceil, has_silk, inv, s.strict_stealth),
                CellKind::Solid { falling: true, .. }
            )
        {
            return true;
        }
        for cell in [p, head] {
            let ck = classify_cell(game, cell, has_silk, inv, s.strict_stealth);
            match ck {
                CellKind::Unloaded | CellKind::Unbreakable | CellKind::Liquid => return true,
                CellKind::Air if s.avoid_caves && !own_cells.contains(&cell) => return true,
                CellKind::Solid { unrestorable: true, .. } if s.strict_stealth => return true,
                _ => {}
            }
            if s.avoid_liquids {
                for d in DIRS6 {
                    let nb = [cell[0] + d[0], cell[1] + d[1], cell[2] + d[2]];
                    if matches!(classify_cell(game, nb, has_silk, inv, s.strict_stealth), CellKind::Liquid) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

// -----------------------------------------------------------------------------
// The way, the open stretch and the hazards, in the world
// -----------------------------------------------------------------------------

const PATH_COLOR: u32 = 0xFFFF_3030;
const GOAL_COLOR: u32 = 0xC030_FF60;

/// An outline around the cells from `from` to `to`.
fn outline(scene: &mut Scene, from: [i32; 3], to: [i32; 3], color: u32, width: f32) {
    let min = [0, 1, 2].map(|i| f64::from(from[i]) + 0.02);
    let max = [0, 1, 2].map(|i| f64::from(to[i]) + 0.98);
    scene.add(Shape::Outline { min, max, color, width }, true);
}

pub(in crate::game) fn scene(game: &Game<'_>, scene: &mut Scene) {
    if !game.playing() || game.player.is_none() {
        return;
    }
    struct Seen {
        way: Vec<[i32; 3]>,
        trail: Vec<[i32; 3]>,
        goal: Option<([i32; 3], bool)>,
        open: Vec<[i32; 3]>,
        hazards: Vec<st::Hazard>,
        shulker: Option<[i32; 3]>,
    }
    let seen = runtime::with(|rt| {
        let r = &rt.registry;
        if !r.is_on(st::ID) || r.panicked() {
            return None;
        }
        let t = &rt.modules.stealth_tunnel;
        let at = t.at.min(t.trail.len().saturating_sub(1));
        // The way from here: on to the end of the trail and the plan, or back to its start.
        let way = if !r.bool(st::ID, "render_path") {
            Vec::new()
        } else if t.stage == Stage::Return {
            t.trail.iter().take(at + 1).rev().copied().collect()
        } else {
            let ahead = t.trail.iter().skip(at).copied();
            let planned = t.path.iter().copied().filter(|_| t.stage == Stage::Dig);
            ahead.chain(planned).collect()
        };
        let goal = t
            .goal
            .filter(|_| r.bool(st::ID, "render_path"))
            .map(|g| (g, r.choice(st::ID, "altitude") == "match_target"));
        let open = if r.bool(st::ID, "render_backfill") {
            t.backfill.entries.iter().map(|e| e.pos).collect()
        } else {
            Vec::new()
        };
        let hazards = t
            .hazards
            .iter()
            .copied()
            .filter(|h| {
                let mark = match h.kind {
                    HazardKind::Liquid => "lava",
                    HazardKind::Bedrock => "bedrock",
                    HazardKind::Cave => "caves",
                    HazardKind::Falling => "gravel",
                    HazardKind::Unrestorable => "no_silk",
                };
                r.has(st::ID, "hazard_marks", mark)
            })
            .collect();
        Some(Seen {
            way,
            trail: t.trail.iter().skip(at).copied().chain(t.path.iter().copied()).collect(),
            goal,
            open,
            hazards,
            shulker: t.shulker.as_ref().map(|s| s.spot),
        })
    });
    let Some(seen) = seen else { return };

    for pair in run::corners(&seen.way).windows(2) {
        let [a, b] = [pair[0], pair[1]].map(|c| [f64::from(c[0]) + 0.5, f64::from(c[1]) + 0.1, f64::from(c[2]) + 0.5]);
        scene.add(Shape::Line { from: a, to: b, color: PATH_COLOR, width: 3.0 }, true);
    }
    if let Some((g, exact)) = seen.goal {
        if exact {
            outline(scene, g, [g[0], g[1] + 1, g[2]], GOAL_COLOR, 2.0);
        } else {
            let base = [f64::from(g[0]) + 0.5, f64::from(g[1]), f64::from(g[2]) + 0.5];
            scene.add(Shape::Beam { base, height: 64.0, color: GOAL_COLOR }, true);
        }
    }
    for (from, to) in run::merge_cells(&seen.open) {
        outline(scene, from, to, 0x90A7_8BFA, 1.0);
    }
    for (kind, color) in [
        (HazardKind::Liquid, 0xB0FF_5A1F),
        (HazardKind::Bedrock, 0x5094_A3B8),
        (HazardKind::Falling, 0x90FA_CC15),
        (HazardKind::Cave, 0x70F5_9E0B),
        (HazardKind::Unrestorable, 0x80E8_79F9),
    ] {
        // Only what borders the way: the rest of what the planner looked at is noise.
        let cells: Vec<[i32; 3]> = seen
            .hazards
            .iter()
            .filter(|h| h.kind == kind && (run::near(&seen.trail, h.pos, 2)))
            .map(|h| h.pos)
            .collect();
        for (from, to) in run::merge_cells(&cells) {
            outline(scene, from, to, color, 1.0);
        }
    }
    if let Some(spot) = seen.shulker {
        outline(scene, spot, spot, 0xEEF4_72B6, 1.5);
    }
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
                return vec![::mors::core::lang::tr("Opening Stealth Tunnel waypoint picker...").into_owned()];
            }
            let name = args[1..].join(" ");
            let resolved = runtime::with(|rt| {
                let r = resolve_waypoint(&rt.modules.waypoints.book, &name, dim);
                if r.is_some() {
                    let _ = rt.registry.set(st::ID, "target_mode", ::mors::core::setting::Value::Choice(0));
                    let _ = rt.registry.set(st::ID, "waypoint", ::mors::core::setting::Value::Text(name.clone()));
                    rt.modules.stealth_tunnel.retarget();
                    rt.modules.stealth_tunnel.locked_y = None;
                    rt.modules.stealth_tunnel.pause_reason = None;
                    rt.modules.stealth_tunnel.notified_key.clear();
                    if rt.modules.stealth_tunnel.phase == Phase::Paused {
                        rt.modules.stealth_tunnel.phase = Phase::Idle;
                    }
                }
                r
            });
            match resolved {
                Some(p) => vec![::mors::core::lang::trf(
                    "Stealth Tunnel waypoint '{name}' -> X {x} Z {z} (Y {y} in {dim})",
                    &[
                        ("name", &name),
                        ("x", &p[0].to_string()),
                        ("z", &p[2].to_string()),
                        ("y", &p[1].to_string()),
                        ("dim", &short_dim(dim)),
                    ],
                )],
                None => vec![::mors::core::lang::trf(
                    "Waypoint '{name}' not found or unreachable from {dim}. See .tunnel list.",
                    &[("name", &name), ("dim", &short_dim(dim))],
                )],
            }
        }
        Some("goto" | "coords") => {
            // Accept either `.tunnel goto <x> <z>` (keeps current Y) or `.tunnel goto <x> <y> <z>`
            let parsed = if args.len() == 3 {
                match (args[1].parse::<i64>(), args[2].parse::<i64>()) {
                    (Ok(x), Ok(z)) => Ok((x, None, z)),
                    _ => Err(::mors::core::lang::tr("Use .tunnel goto <x> <z> or .tunnel goto <x> <y> <z>")),
                }
            } else if args.len() >= 4 {
                match (args[1].parse::<i64>(), args[2].parse::<i64>(), args[3].parse::<i64>()) {
                    (Ok(x), Ok(y), Ok(z)) => Ok((x, Some(y), z)),
                    _ => Err(::mors::core::lang::tr("Coordinates must be integers.")),
                }
            } else {
                Err(::mors::core::lang::tr("Use .tunnel goto <x> <z> or .tunnel goto <x> <y> <z>"))
            };
            match parsed {
                Ok((x, y_opt, z)) => {
                    runtime::with(|rt| {
                        let _ = rt.registry.set(st::ID, "target_mode", ::mors::core::setting::Value::Choice(1));
                        let _ = rt.registry.set(st::ID, "target_x", ::mors::core::setting::Value::Int(x));
                        let _ = rt.registry.set(st::ID, "target_z", ::mors::core::setting::Value::Int(z));
                        if let Some(y) = y_opt {
                            let _ = rt.registry.set(
                                st::ID,
                                "target_y",
                                ::mors::core::setting::Value::Int(y.clamp(-64, 320)),
                            );
                        }
                        rt.modules.stealth_tunnel.retarget();
                        rt.modules.stealth_tunnel.locked_y = None;
                        rt.modules.stealth_tunnel.pause_reason = None;
                        rt.modules.stealth_tunnel.notified_key.clear();
                        rt.modules.stealth_tunnel.phase = Phase::Idle;
                        if let Some(i) = rt.registry.index(st::ID) {
                            rt.registry.set_on(i, true);
                        }
                    });
                    if let Some(y) = y_opt {
                        vec![::mors::core::lang::trf(
                            "Stealth Tunnel targeting {x} {y} {z} (enabled).",
                            &[("x", &x.to_string()), ("y", &y.to_string()), ("z", &z.to_string())],
                        )]
                    } else {
                        vec![::mors::core::lang::trf(
                            "Stealth Tunnel targeting X {x} Z {z} at current Y (enabled).",
                            &[("x", &x.to_string()), ("z", &z.to_string())],
                        )]
                    }
                }
                Err(e) => vec![e.into_owned()],
            }
        }
        Some("straight") => {
            runtime::with(|rt| {
                let _ = rt.registry.set(st::ID, "target_mode", ::mors::core::setting::Value::Choice(2));
                rt.modules.stealth_tunnel.straight_dir = None;
                rt.modules.stealth_tunnel.retarget();
                rt.modules.stealth_tunnel.locked_y = None;
                rt.modules.stealth_tunnel.pause_reason = None;
                rt.modules.stealth_tunnel.notified_key.clear();
                if rt.modules.stealth_tunnel.phase == Phase::Paused {
                    rt.modules.stealth_tunnel.phase = Phase::Idle;
                }
            });
            vec![::mors::core::lang::tr("Stealth Tunnel target set to straight ahead.").into_owned()]
        }
        Some("seal") => {
            let on = runtime::with(|rt| {
                let on = rt.registry.is_on(st::ID);
                if on {
                    rt.modules.stealth_tunnel.wrap_up = true;
                    rt.modules.stealth_tunnel.missing_ticks = 0;
                    rt.modules.stealth_tunnel.pause_reason = None;
                    rt.modules.stealth_tunnel.notified_key.clear();
                    if rt.modules.stealth_tunnel.phase == Phase::Paused {
                        rt.modules.stealth_tunnel.phase = Phase::Idle;
                    }
                }
                on
            });
            vec![
                ::mors::core::lang::tr(if on {
                    "Stealth Tunnel: sealing what is open, then off."
                } else {
                    "Stealth Tunnel is off."
                })
                .into_owned(),
            ]
        }
        Some("resume") => {
            runtime::with(|rt| {
                let s = &mut rt.modules.stealth_tunnel;
                s.pause_reason = None;
                s.notified_key.clear();
                s.path.clear();
                s.locked_y = None;
                for e in &mut s.backfill.entries {
                    e.attempts = 0;
                    e.status = BackfillStatus::Pending;
                }
                s.missing_ticks = 0;
                s.phase = Phase::Idle;
            });
            vec![::mors::core::lang::tr("Stealth Tunnel resumed.").into_owned()]
        }
        Some("list") => runtime::with(|rt| {
            let mut out = Vec::new();
            for w in &rt.modules.waypoints.book.points {
                if let Some(p) = waypoints::placed(w, dim, true) {
                    out.push(format!(
                        "- {} [{}] -> X {} Z {} (Y {})",
                        w.name,
                        short_dim(&w.dim),
                        p[0].floor() as i32,
                        p[2].floor() as i32,
                        p[1].floor() as i32
                    ));
                }
            }
            if out.is_empty() {
                vec![::mors::core::lang::tr("No waypoints saved in compatible dimensions.").into_owned()]
            } else {
                out
            }
        }),
        Some("clear") => {
            runtime::with(|rt| {
                rt.modules.stealth_tunnel.backfill.clear();
                rt.modules.stealth_tunnel.retarget();
                rt.modules.stealth_tunnel.trail.clear();
            });
            vec![::mors::core::lang::tr("Stealth Tunnel backfill queue cleared.").into_owned()]
        }
        Some("stop" | "off") => {
            restore_offhand_pickaxe(game);
            abandon_gate(game);
            runtime::with(|rt| {
                if let Some(i) = rt.registry.index(st::ID) {
                    rt.registry.set_on(i, false);
                }
                rt.modules.stealth_tunnel.reset_all();
            });
            vec![::mors::core::lang::tr("Stealth Tunnel stopped.").into_owned()]
        }
        Some("status") | None => runtime::with(|rt| {
            let on = rt.registry.is_on(st::ID);
            let s = &rt.modules.stealth_tunnel;
            let status =
                if s.status.is_empty() { ::mors::core::lang::tr("idle").into_owned() } else { s.status.clone() };
            vec![
                [
                    ::mors::core::lang::trf(
                        "Stealth Tunnel: {state}",
                        &[("state", &::mors::core::lang::tr(if on { "ON" } else { "OFF" }))],
                    ),
                    ::mors::core::lang::trf("phase={phase}", &[("phase", &::mors::core::lang::tr(s.phase.label()))]),
                    format!("Y={:?}", s.locked_y),
                    ::mors::core::lang::trf("queue={n}", &[("n", &s.backfill.entries.len().to_string())]),
                    ::mors::core::lang::trf(
                        "sealed={sealed}/{dug}",
                        &[("sealed", &s.blocks_backfilled.to_string()), ("dug", &s.blocks_dug.to_string())],
                    ),
                    status,
                ]
                .join(" | "),
            ]
        }),
        _ => vec![::mors::core::lang::trf(
            "Use {usage}",
            &[("usage", ".tunnel [wp [name]|goto <x> [y] <z>|straight|seal|resume|list|status|clear|stop]")],
        )],
    }
}
