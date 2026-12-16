//! Stealth Tunnel: digs a `2x1` or `1x1` (lying down / crawling) tunnel toward a Waypoint,
//! coordinates, or straight ahead, and immediately backfills behind using virgin world-seed
//! blocks (falling back to pre-dug snapshot or configured block). Includes Silk Touch preference,
//! pickaxe durability guard, and Mending auto-repair (XP bottles or offhand-swap + XP ores).

use std::collections::BTreeMap;

use crate::kit::{
    self, bold, medium, Align, Ctx, Draw, Field, Look, Rect, Scroll, Ui, BG, DIM, ENTER, ESCAPE,
    GOOD, INK, S2, S3, SOFT,
};
use crate::module::{Category, Info};
use crate::modules::waypoints;
use crate::registry::Registry;
use crate::setting::Setting;

pub const ID: &str = "stealth_tunnel";

pub const SIZES: &[&str] = &["2x1", "1x1"];
pub const TARGET_MODES: &[&str] = &["waypoint", "coords", "straight"];
pub const FALLBACKS: &[&str] = &["netherrack", "cobblestone", "cobbled_deepslate", "stone", "any"];

pub fn info() -> Info {
    Info::new(
        ID,
        "Stealth Tunnel",
        Category::Movement,
        "Digs a 2x1 or 1x1 crawl tunnel toward a target and backfills behind from the world seed.",
    )
    .alias("stealth_miner")
    .alias("tunnel")
    .alias("secret_tunnel")
    .setting(
        Setting::choice("size", "Tunnel size", SIZES, "2x1")
            .help("2x1 walks upright (Baritone optional); 1x1 crawls prone to leave a single-block trace."),
    )
    .setting(
        Setting::choice("target_mode", "Target", TARGET_MODES, "waypoint")
            .help("Follow a Waypoint, fixed coordinates, or dig straight ahead."),
    )
    .setting(
        Setting::text("waypoint", "Waypoint", "")
            .shown_when("target_mode", &["waypoint"])
            .help("Target waypoint name (.tunnel wp <name>, or click Browse waypoints below)."),
    )
    .setting(
        Setting::action("browse_waypoints", "Waypoints", "Pick")
            .shown_when("target_mode", &["waypoint"])
            .help("Open your saved waypoints list and pick one."),
    )
    .setting(
        Setting::int("target_x", "Target X", 0, -30_000_000, 30_000_000)
            .shown_when("target_mode", &["coords"]),
    )
    .setting(
        Setting::int("target_y", "Target Y", 64, -64, 320)
            .shown_when("target_mode", &["coords"]),
    )
    .setting(
        Setting::int("target_z", "Target Z", 0, -30_000_000, 30_000_000)
            .shown_when("target_mode", &["coords"]),
    )
    .setting(
        Setting::bool("use_baritone", "Use Baritone (2x1)", true)
            .help("Let Baritone pathfind in 2x1 mode while Stealth Tunnel restores dug blocks behind you."),
    )
    .setting(
        Setting::bool("use_seed", "Backfill by seed", true)
            .help("Query the world seed terrain so backfill matches natural blocks even before digging."),
    )
    .setting(
        Setting::bool("silk_touch", "Prefer Silk Touch", true)
            .help("Use a Silk Touch pickaxe for digging so stone, deepslate, and ores stay intact for backfill."),
    )
    .setting(
        Setting::int("min_durability", "Min durability", 15, 0, 500)
            .group("Protection & Repair")
            .help("Stop digging if the best usable pickaxe is at or below this durability."),
    )
    .setting(
        Setting::bool("auto_repair", "Auto repair (Mending)", true)
            .group("Protection & Repair")
            .help("When durability drops below Repair below, heal via XP bottles or nearby XP ores (offhand Mending swap)."),
    )
    .setting(
        Setting::int("repair_below", "Repair below", 40, 5, 400)
            .group("Protection & Repair")
            .shown_when("auto_repair", &["on"]),
    )
    .setting(
        Setting::int("repair_to", "Repair to", 250, 20, 1500)
            .group("Protection & Repair")
            .shown_when("auto_repair", &["on"]),
    )
    .setting(
        Setting::bool("use_xp_bottles", "Use XP bottles", true)
            .group("Protection & Repair")
            .shown_when("auto_repair", &["on"]),
    )
    .setting(
        Setting::bool("plug_liquids", "Plug liquids", true)
            .help("Seal exposed lava or water pockets adjacent to the tunnel."),
    )
    .setting(
        Setting::choice("fallback_block", "Fallback block", FALLBACKS, "netherrack")
            .help("Block to backfill with if the exact original/seed block is not in inventory."),
    )
    .setting(Setting::int("per_tick", "Backfills per tick", 2, 1, 6))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TunnelSize {
    TwoByOne,
    OneByOne,
}

impl TunnelSize {
    pub fn from_choice(choice: &str) -> Self {
        if choice == "1x1" { Self::OneByOne } else { Self::TwoByOne }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TargetMode {
    Waypoint,
    Coords,
    Straight,
}

impl TargetMode {
    pub fn from_choice(choice: &str) -> Self {
        match choice {
            "coords" => Self::Coords,
            "straight" => Self::Straight,
            _ => Self::Waypoint,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub size: TunnelSize,
    pub target_mode: TargetMode,
    pub waypoint: String,
    pub target_coords: [i32; 3],
    pub use_baritone: bool,
    pub use_seed: bool,
    pub silk_touch: bool,
    pub min_durability: u32,
    pub auto_repair: bool,
    pub repair_below: u32,
    pub repair_to: u32,
    pub use_xp_bottles: bool,
    pub plug_liquids: bool,
    pub fallback_block: String,
    pub per_tick: usize,
}

impl Settings {
    pub fn from(r: &Registry) -> Self {
        let min_durability = r.int(ID, "min_durability").max(0) as u32;
        let repair_below = r.int(ID, "repair_below").max(1) as u32;
        let repair_to = (r.int(ID, "repair_to").max(1) as u32).max(repair_below);
        Self {
            size: TunnelSize::from_choice(r.choice(ID, "size")),
            target_mode: TargetMode::from_choice(r.choice(ID, "target_mode")),
            waypoint: r.text(ID, "waypoint").trim().to_owned(),
            target_coords: [
                r.int(ID, "target_x") as i32,
                r.int(ID, "target_y") as i32,
                r.int(ID, "target_z") as i32,
            ],
            use_baritone: r.bool(ID, "use_baritone"),
            use_seed: r.bool(ID, "use_seed"),
            silk_touch: r.bool(ID, "silk_touch"),
            min_durability,
            auto_repair: r.bool(ID, "auto_repair"),
            repair_below,
            repair_to,
            use_xp_bottles: r.bool(ID, "use_xp_bottles"),
            plug_liquids: r.bool(ID, "plug_liquids"),
            fallback_block: r.choice(ID, "fallback_block").to_owned(),
            per_tick: r.int(ID, "per_tick").clamp(1, 6) as usize,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackfillEntry {
    pub pos: [i32; 3],
    pub expected_block: String,
    pub tick_dug: u64,
    pub seeded: bool,
}

pub const DEFAULT_MAX_ENTRIES: usize = 256;

#[derive(Clone, Debug)]
pub struct BackfillQueue {
    pub entries: Vec<BackfillEntry>,
    pub max_entries: usize,
}

impl Default for BackfillQueue {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_ENTRIES)
    }
}

impl BackfillQueue {
    pub fn new(max_entries: usize) -> Self {
        Self { entries: Vec::new(), max_entries: max_entries.max(8) }
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn record(&mut self, pos: [i32; 3], expected_block: String, tick_dug: u64, seeded: bool) {
        if !is_restorable_block(&expected_block) {
            return;
        }
        if let Some(existing) = self.entries.iter_mut().find(|e| e.pos == pos) {
            if seeded && !existing.seeded {
                existing.expected_block = expected_block;
                existing.seeded = true;
            }
            existing.tick_dug = existing.tick_dug.min(tick_dug);
            return;
        }
        let cap = self.max_entries.max(8);
        while self.entries.len() >= cap {
            self.entries.remove(0);
        }
        self.entries.push(BackfillEntry { pos, expected_block, tick_dug, seeded });
    }

    pub fn remove_at(&mut self, pos: [i32; 3]) {
        self.entries.retain(|e| e.pos != pos);
    }

    pub fn prune_far(&mut self, eye: [f64; 3], max_keep_dist: f64) {
        let max_sq = max_keep_dist * max_keep_dist;
        self.entries.retain(|e| dist_sq_block(eye, e.pos) <= max_sq);
    }

    /// Eligible backfill cells whose block box does not overlap the player's current AABB,
    /// within `reach` of `eye`, sorted farthest-first (soonest to fall out of reach).
    pub fn candidates(
        &self,
        player_pos: [f64; 3],
        eye: [f64; 3],
        size: TunnelSize,
        reach: f64,
    ) -> Vec<([i32; 3], &str)> {
        let (pmin, pmax) = player_box(player_pos, size);
        let max_sq = reach * reach;
        let mut out: Vec<(f64, [i32; 3], &str)> = self
            .entries
            .iter()
            .filter_map(|e| {
                let d2 = dist_sq_block(eye, e.pos);
                if d2 > max_sq || overlaps_block(pmin, pmax, e.pos) {
                    return None;
                }
                Some((d2, e.pos, e.expected_block.as_str()))
            })
            .collect();
        out.sort_by(|a, b| b.0.total_cmp(&a.0));
        out.into_iter().map(|(_, p, s)| (p, s)).collect()
    }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub backfill: BackfillQueue,
    /// Snapshot of nearby solid blocks before digging (`pos -> block_id`).
    pub seen_solids: BTreeMap<[i32; 3], String>,
    pub repairing: bool,
    pub repair_origin_slot: Option<usize>,
    pub baritone_goal: Option<[i32; 3]>,
    pub dig_progress: Option<([i32; 3], f32)>,
    pub walk: bool,
    pub jump: bool,
    pub sneak: bool,
    pub steer_yaw: Option<f32>,
    pub status: String,
    pub tick_counter: u64,
    pub crawl_trapdoor: Option<[i32; 3]>,
    pub straight_dir: Option<[i32; 3]>,
    pub stop_notified: bool,
    pub repair_notified: bool,
    pub xp_throw_cooldown: u32,
}

impl State {
    pub fn reset_motion(&mut self) {
        self.walk = false;
        self.jump = false;
        self.sneak = false;
        self.steer_yaw = None;
        self.dig_progress = None;
    }

    pub fn reset_all(&mut self) {
        self.reset_motion();
        self.baritone_goal = None;
        self.crawl_trapdoor = None;
        self.straight_dir = None;
        self.repairing = false;
        self.repair_origin_slot = None;
        self.stop_notified = false;
        self.repair_notified = false;
        self.xp_throw_cooldown = 0;
        self.seen_solids.clear();
        self.status.clear();
    }
}

pub fn player_box(feet: [f64; 3], size: TunnelSize) -> ([f64; 3], [f64; 3]) {
    let hw = 0.35;
    let h = match size {
        TunnelSize::TwoByOne => 1.85,
        TunnelSize::OneByOne => 0.65,
    };
    ([feet[0] - hw, feet[1] - 0.05, feet[2] - hw], [feet[0] + hw, feet[1] + h, feet[2] + hw])
}

pub fn overlaps_block(box_min: [f64; 3], box_max: [f64; 3], pos: [i32; 3]) -> bool {
    let bx0 = f64::from(pos[0]);
    let by0 = f64::from(pos[1]);
    let bz0 = f64::from(pos[2]);
    box_min[0] < bx0 + 1.0
        && box_max[0] > bx0
        && box_min[1] < by0 + 1.0
        && box_max[1] > by0
        && box_min[2] < bz0 + 1.0
        && box_max[2] > bz0
}

fn dist_sq_block(eye: [f64; 3], p: [i32; 3]) -> f64 {
    let dx = f64::from(p[0]) + 0.5 - eye[0];
    let dy = f64::from(p[1]) + 0.5 - eye[1];
    let dz = f64::from(p[2]) + 0.5 - eye[2];
    dx * dx + dy * dy + dz * dz
}

/// Resolves a saved waypoint name against `book` for `dim` using Overworld <-> Nether 1:8 scaling.
pub fn resolve_waypoint(book: &waypoints::Book, name: &str, dim: &str) -> Option<[i32; 3]> {
    let q = name.trim();
    if q.is_empty() {
        return None;
    }
    let found = book
        .points
        .iter()
        .find(|w| w.name.eq_ignore_ascii_case(q))
        .or_else(|| {
            let ql = q.to_ascii_lowercase();
            book.points.iter().find(|w| w.name.to_ascii_lowercase().starts_with(&ql))
        })?;
    let p = waypoints::placed(found, dim, true)?;
    Some([p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32])
}

/// Blocks that yield XP orbs when broken with a non-Silk-Touch pickaxe.
/// Strictly excludes iron, gold, and copper ores (no XP drop in vanilla).
pub fn is_xp_ore(block_id: &str) -> bool {
    let short = block_id.strip_prefix("minecraft:").unwrap_or(block_id);
    matches!(
        short,
        "coal_ore"
            | "deepslate_coal_ore"
            | "diamond_ore"
            | "deepslate_diamond_ore"
            | "emerald_ore"
            | "deepslate_emerald_ore"
            | "lapis_ore"
            | "deepslate_lapis_ore"
            | "redstone_ore"
            | "deepslate_redstone_ore"
            | "nether_quartz_ore"
            | "nether_gold_ore"
            | "sculk"
    )
}

pub fn is_restorable_block(block_id: &str) -> bool {
    let short = block_id.strip_prefix("minecraft:").unwrap_or(block_id);
    !short.is_empty()
        && !matches!(
            short,
            "air"
                | "cave_air"
                | "void_air"
                | "water"
                | "lava"
                | "bedrock"
                | "fire"
                | "soul_fire"
                | "nether_portal"
                | "end_portal"
                | "end_portal_frame"
                | "barrier"
                | "spawner"
                | "trial_spawner"
        )
        && !short.ends_with("_trapdoor")
}

/// Maps world block IDs to an item ID suitable for replacing that block when Silk Touch is or isn't used.
pub fn normalize_drop_to_block(block_id: &str) -> String {
    let short = block_id.strip_prefix("minecraft:").unwrap_or(block_id);
    let mapped = match short {
        "infested_stone" => "stone",
        "infested_cobblestone" => "cobblestone",
        "infested_deepslate" => "deepslate",
        "infested_stone_bricks" => "stone_bricks",
        "infested_mossy_stone_bricks" => "mossy_stone_bricks",
        "infested_cracked_stone_bricks" => "cracked_stone_bricks",
        "infested_chiseled_stone_bricks" => "chiseled_stone_bricks",
        _ => short,
    };
    format!("minecraft:{mapped}")
}

/// Candidate item IDs (in preference order) that match an original/seed block name,
/// e.g. stone also accepts cobblestone if stone isn't in inventory, deepslate also accepts cobbled_deepslate.
pub fn matching_items_for(block_id: &str) -> Vec<&'static str> {
    let short = block_id.strip_prefix("minecraft:").unwrap_or(block_id);
    match short {
        "stone" => vec!["minecraft:stone", "minecraft:cobblestone"],
        "deepslate" => vec!["minecraft:deepslate", "minecraft:cobbled_deepslate"],
        "grass_block" | "mycelium" | "podzol" => vec!["minecraft:grass_block", "minecraft:dirt"],
        _ => Vec::new(),
    }
}

pub fn fallback_item_id(choice: &str) -> Option<&'static str> {
    match choice {
        "netherrack" => Some("minecraft:netherrack"),
        "cobblestone" => Some("minecraft:cobblestone"),
        "cobbled_deepslate" => Some("minecraft:cobbled_deepslate"),
        "stone" => Some("minecraft:stone"),
        _ => None,
    }
}

pub fn cardinal_from_yaw(yaw: f32) -> [i32; 3] {
    let rad = f64::from(yaw).to_radians();
    let x = -rad.sin();
    let z = rad.cos();
    if x.abs() >= z.abs() {
        [if x >= 0.0 { 1 } else { -1 }, 0, 0]
    } else {
        [0, 0, if z >= 0.0 { 1 } else { -1 }]
    }
}

pub fn yaw_for_dir(dx: i32, dz: i32) -> f32 {
    ((-f64::from(dx)).atan2(f64::from(dz))).to_degrees() as f32
}

pub fn cardinal_toward(from: [i32; 3], target: [i32; 3]) -> [i32; 3] {
    let dx = target[0] - from[0];
    let dz = target[2] - from[2];
    if dx == 0 && dz == 0 {
        return [0, 0, 0];
    }
    if dx.abs() >= dz.abs() {
        [dx.signum(), 0, 0]
    } else {
        [0, 0, dz.signum()]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StepPlan {
    pub next_feet: [i32; 3],
    pub dig: Vec<[i32; 3]>,
    pub liquid_checks: Vec<[i32; 3]>,
    pub dy: i32,
}

/// Computes the next block column, cells to dig, liquid seal check points, and vertical delta.
pub fn step_plan(
    feet: [i32; 3],
    target: Option<[i32; 3]>,
    straight_dir: [i32; 3],
    size: TunnelSize,
) -> StepPlan {
    let (horiz, dy) = match target {
        Some(t) => {
            let h = cardinal_toward(feet, t);
            let h_dist = (t[0] - feet[0]).abs() + (t[2] - feet[2]).abs();
            let v_delta = t[1] - feet[1];
            let dy = if v_delta > 0 && h_dist >= v_delta {
                1
            } else if v_delta < 0 && h_dist >= -v_delta {
                -1
            } else if h == [0, 0, 0] {
                v_delta.signum()
            } else {
                0
            };
            let horiz = if h == [0, 0, 0] { straight_dir } else { h };
            (horiz, dy)
        }
        None => (straight_dir, 0),
    };

    let nx = feet[0] + horiz[0];
    let nz = feet[2] + horiz[2];
    let y = feet[1];
    let next_feet = [nx, y + dy, nz];

    let mut dig = Vec::new();
    match (size, dy) {
        (TunnelSize::TwoByOne, 0) => {
            dig.push([nx, y + 1, nz]);
            dig.push([nx, y, nz]);
        }
        (TunnelSize::TwoByOne, 1) => {
            dig.push([feet[0], y + 2, feet[2]]);
            dig.push([nx, y + 2, nz]);
            dig.push([nx, y + 1, nz]);
        }
        (TunnelSize::TwoByOne, -1) => {
            dig.push([nx, y + 1, nz]);
            dig.push([nx, y, nz]);
            dig.push([nx, y - 1, nz]);
        }
        (TunnelSize::OneByOne, 0) => {
            dig.push([nx, y, nz]);
        }
        (TunnelSize::OneByOne, 1) => {
            dig.push([feet[0], y + 1, feet[2]]);
            dig.push([nx, y + 1, nz]);
        }
        (TunnelSize::OneByOne, -1) => {
            dig.push([nx, y, nz]);
            dig.push([nx, y - 1, nz]);
        }
        _ => {}
    }

    let side = [horiz[2], 0, -horiz[0]];
    let mut liquid_checks = Vec::new();
    for &c in &dig {
        liquid_checks.push([c[0] + horiz[0], c[1], c[2] + horiz[2]]);
        liquid_checks.push([c[0] + side[0], c[1], c[2] + side[2]]);
        liquid_checks.push([c[0] - side[0], c[1], c[2] - side[2]]);
        liquid_checks.push([c[0], c[1] + 1, c[2]]);
        liquid_checks.push([c[0], c[1] - 1, c[2]]);
    }

    StepPlan { next_feet, dig, liquid_checks, dy }
}

#[derive(Clone, Debug)]
pub struct PickCandidate {
    pub slot: usize,
    pub durability: u32,
    pub max_durability: u32,
    pub silk_touch: bool,
    pub mending: bool,
    pub efficiency: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolAction {
    UseTool { slot: usize },
    StartRepair { damaged_slot: usize },
    ContinueRepair { damaged_slot: usize },
    StopLowDurability,
}

/// Evaluates pickaxe durability guard, Mending repair hysteresis, and best dig pickaxe selection.
pub fn evaluate_tools(
    tools: &[PickCandidate],
    prefer_silk: bool,
    min_durability: u32,
    auto_repair: bool,
    repair_below: u32,
    repair_to: u32,
    was_repairing: bool,
) -> ToolAction {
    if tools.is_empty() {
        return ToolAction::StopLowDurability;
    }
    let best_dig = |only_safe: bool| -> Option<&PickCandidate> {
        tools
            .iter()
            .filter(|t| !only_safe || t.durability > min_durability)
            .max_by_key(|t| {
                (
                    t.silk_touch == prefer_silk,
                    t.efficiency,
                    t.durability > min_durability,
                    t.durability,
                )
            })
    };

    if auto_repair {
        if was_repairing {
            if let Some(m) = tools.iter().find(|t| t.mending && t.durability < repair_to) {
                return ToolAction::ContinueRepair { damaged_slot: m.slot };
            }
        }
        let primary = best_dig(false);
        if let Some(p) = primary
            && p.mending
            && p.durability <= repair_below.max(min_durability)
        {
            return ToolAction::StartRepair { damaged_slot: p.slot };
        }
    }

    if let Some(p) = best_dig(true) {
        ToolAction::UseTool { slot: p.slot }
    } else {
        ToolAction::StopLowDurability
    }
}

// -----------------------------------------------------------------------------
// Waypoint Picker GUI Window
// -----------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct WaypointOption {
    pub name: String,
    pub dim_label: String,
    pub raw_pos: [i32; 3],
    pub scaled_pos: [i32; 3],
    pub dist_m: f64,
    pub same_dim: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TunnelAct {
    Select(String),
    Close,
}

#[derive(Clone, Copy)]
enum Hit {
    Close,
    Search,
    ClearSearch,
    Row(usize),
}

type H<'a> = Ui<'a, Hit>;

pub struct WaypointPicker {
    pub entries: Vec<WaypointOption>,
    pub current: String,
    pub search: Field,
    scroll: Scroll,
    hits: Vec<(Rect, Hit)>,
    shown: Vec<usize>,
}

impl WaypointPicker {
    pub fn new(entries: Vec<WaypointOption>, current: String) -> Self {
        Self {
            entries,
            current,
            search: Field { focused: true, ..Field::default() },
            scroll: Scroll::default(),
            hits: Vec::new(),
            shown: Vec::new(),
        }
    }

    pub fn filtered(&self) -> Vec<usize> {
        let q = self.search.text.trim().to_ascii_lowercase();
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| q.is_empty() || e.name.to_ascii_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect()
    }

    pub fn frame(&mut self, cx: &Ctx<'_>) -> Vec<Draw> {
        let mut ui = H::new(cx);
        let screen = cx.size;
        let w = 520.0f32.min(screen[0] - 40.0).max(300.0);
        let h = 420.0f32.min(screen[1] - 40.0).max(240.0);
        let x = ((screen[0] - w) * 0.5).round();
        let y = ((screen[1] - h) * 0.5).round();
        ui.rect([0.0, 0.0, screen[0], screen[1]], 0.0, 0x91000000);
        ui.rect([x, y, w, h], 12.0, BG);
        ui.rect([x, y, w, 48.0], 12.0, S2);

        ui.text([x + 20.0, y + 14.0], "Stealth Tunnel — Choose Waypoint", bold(16), INK);
        ui.text(
            [x + 20.0, y + 34.0],
            "Select a waypoint (Nether <-> Overworld 1:8 coordinates shown)",
            medium(11),
            DIM,
        );
        ui.button([x + w - 92.0, y + 14.0, 72.0, 26.0], "Close", None, Look::Plain, Hit::Close);

        let bar_y = y + 58.0;
        let clear_w = 28.0;
        let field_rect = [x + 20.0, bar_y, w - 40.0 - clear_w - 6.0, 28.0];
        ui.field(field_rect, Some("search"), &self.search, "Search waypoints...", Hit::Search);
        let clear = [x + w - 20.0 - clear_w, bar_y, clear_w, 28.0];
        ui.rect(clear, 6.0, if ui.hover(clear) { S3 } else { S2 });
        ui.icon_in(clear, "x", 12.0, DIM);
        ui.hit(clear, Hit::ClearSearch);

        let area = [x + 20.0, bar_y + 36.0, w - 40.0, (y + h - 54.0 - (bar_y + 36.0)).max(60.0)];
        ui.rect(area, 10.0, S2);
        ui.clip(area);

        self.shown = self.filtered();
        let row_h = 40.0;
        let y_off = self.scroll.lay(self.shown.len() as f32 * (row_h + 4.0), area[3] - 12.0);
        if self.shown.is_empty() {
            ui.line(
                area,
                "No waypoints found. Add one with .wp add <name>",
                medium(13),
                DIM,
                Align::Middle,
            );
        } else {
            let mut cy = area[1] + 6.0 + y_off;
            for &idx in &self.shown {
                let entry = &self.entries[idx];
                let r = [area[0] + 6.0, cy, area[2] - 12.0, row_h];
                cy += row_h + 4.0;
                if r[1] + r[3] < area[1] || r[1] > area[1] + area[3] {
                    continue;
                }
                let selected = entry.name.eq_ignore_ascii_case(&self.current);
                let hover = ui.hover(r);
                let bg: kit::Argb = if selected {
                    ui.cx.accent
                } else if hover {
                    S3
                } else {
                    0xdc1c1e26
                };
                ui.rect(r, 7.0, bg);
                ui.text(
                    [r[0] + 10.0, r[1] + 5.0],
                    &entry.name,
                    bold(13),
                    if selected { BG } else { INK },
                );
                let coords = format!(
                    "{} -> {} {} {}  ({:.0}m)",
                    entry.dim_label,
                    entry.scaled_pos[0],
                    entry.scaled_pos[1],
                    entry.scaled_pos[2],
                    entry.dist_m
                );
                ui.text(
                    [r[0] + 10.0, r[1] + 22.0],
                    &coords,
                    medium(11),
                    if selected { BG } else { SOFT },
                );
                if selected {
                    ui.line([r[0] + r[2] - 74.0, r[1], 64.0, r[3]], "SELECTED", bold(11), GOOD, Align::Right);
                }
                ui.hit(r, Hit::Row(idx));
            }
        }
        ui.unclip();
        if self.scroll.content > area[3] {
            ui.scrollbar([area[0] + area[2] - 5.0, area[1] + 4.0, 3.0, area[3] - 8.0], &self.scroll);
        }

        ui.line(
            [x + 20.0, y + h - 42.0, w - 40.0, 28.0],
            "Click a waypoint (or press Enter for first match) to set Stealth Tunnel target.",
            medium(11),
            DIM,
            Align::Middle,
        );

        self.hits = ui.hits;
        ui.draws
    }

    pub fn press(&mut self, at: [f32; 2], button: u8) -> Vec<TunnelAct> {
        if button != 0 {
            return Vec::new();
        }
        let Some((_, hit)) = kit::at(&self.hits, at) else {
            return vec![TunnelAct::Close];
        };
        match hit {
            Hit::Close => vec![TunnelAct::Close],
            Hit::Search => {
                self.search.focused = true;
                Vec::new()
            }
            Hit::ClearSearch => {
                self.search.text.clear();
                self.search.all = false;
                Vec::new()
            }
            Hit::Row(idx) => {
                if let Some(entry) = self.entries.get(idx) {
                    vec![TunnelAct::Select(entry.name.clone())]
                } else {
                    Vec::new()
                }
            }
        }
    }

    pub fn scroll(&mut self, notches: f32) {
        self.scroll.wheel(notches * 1.5);
    }

    pub fn key(&mut self, key: &str, command: bool) -> Vec<TunnelAct> {
        if key == ESCAPE {
            return vec![TunnelAct::Close];
        }
        if key == ENTER {
            if let Some(&first) = self.shown.first()
                && let Some(entry) = self.entries.get(first)
            {
                return vec![TunnelAct::Select(entry.name.clone())];
            }
            return vec![TunnelAct::Close];
        }
        if command && key.eq_ignore_ascii_case("a") {
            self.search.select_all();
            return Vec::new();
        }
        self.search.key(key);
        Vec::new()
    }

    pub fn char(&mut self, c: char) {
        if self.search.text.chars().count() < 48 {
            self.search.char(c);
        }
    }

    pub fn paste(&mut self, text: &str) {
        self.search.paste(&text.chars().take(48).collect::<String>());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::waypoints::{Book, Waypoint};

    #[test]
    fn waypoint_scales_overworld_to_nether() {
        let mut book = Book::default();
        book.points.push(Waypoint {
            name: "HomeBase".into(),
            pos: [800, 64, -1600],
            dim: "minecraft:overworld".into(),
            color: 0xffffff,
            shown: true,
        });
        assert_eq!(resolve_waypoint(&book, "homebase", "minecraft:the_nether"), Some([100, 64, -200]));
        assert_eq!(resolve_waypoint(&book, "home", "minecraft:overworld"), Some([800, 64, -1600]));
        assert_eq!(resolve_waypoint(&book, "home", "minecraft:the_end"), None);
        assert_eq!(resolve_waypoint(&book, "missing", "minecraft:overworld"), None);
    }

    #[test]
    fn xp_ore_strictly_excludes_iron_gold_copper() {
        for ok in [
            "minecraft:coal_ore",
            "minecraft:deepslate_coal_ore",
            "minecraft:diamond_ore",
            "minecraft:deepslate_diamond_ore",
            "minecraft:emerald_ore",
            "minecraft:lapis_ore",
            "minecraft:redstone_ore",
            "minecraft:nether_quartz_ore",
            "minecraft:nether_gold_ore",
            "minecraft:sculk",
        ] {
            assert!(is_xp_ore(ok), "{ok} should be an XP ore");
        }
        for bad in [
            "minecraft:iron_ore",
            "minecraft:deepslate_iron_ore",
            "minecraft:gold_ore",
            "minecraft:deepslate_gold_ore",
            "minecraft:copper_ore",
            "minecraft:deepslate_copper_ore",
            "minecraft:ancient_debris",
            "minecraft:stone",
        ] {
            assert!(!is_xp_ore(bad), "{bad} must NOT be an XP ore");
        }
    }

    #[test]
    fn default_state_backfill_queue_records_without_panicking() {
        let mut s = State::default();
        assert_eq!(s.backfill.max_entries, DEFAULT_MAX_ENTRIES);
        s.backfill.record([1, 64, 2], "minecraft:stone".into(), 10, false);
        assert_eq!(s.backfill.entries.len(), 1);
        // Even a manually zeroed max_entries must never panic on record().
        let mut zeroed = BackfillQueue { entries: Vec::new(), max_entries: 0 };
        zeroed.record([1, 64, 2], "minecraft:stone".into(), 10, false);
        assert_eq!(zeroed.entries.len(), 1);
    }

    #[test]
    fn backfill_queue_aabb_clearance_and_dedup() {
        let mut q = BackfillQueue::new(32);
        q.record([0, 64, 0], "minecraft:netherrack".into(), 1, false);
        q.record([0, 64, 0], "minecraft:basalt".into(), 5, true);
        assert_eq!(q.entries.len(), 1);
        assert_eq!(q.entries[0].expected_block, "minecraft:basalt");
        q.record([-2, 64, 0], "minecraft:netherrack".into(), 6, true);
        q.record([-3, 64, 0], "minecraft:netherrack".into(), 7, true);
        q.record([-7, 64, 0], "minecraft:netherrack".into(), 8, true);

        // Player standing at [0.5, 64.0, 0.5] overlaps [0, 64, 0], clears -2 and -3, [-7, 64, 0] out of reach.
        let cands = q.candidates([0.5, 64.0, 0.5], [0.5, 65.62, 0.5], TunnelSize::TwoByOne, 5.0);
        assert_eq!(
            cands,
            vec![([-3, 64, 0], "minecraft:netherrack"), ([-2, 64, 0], "minecraft:netherrack")]
        );

        // 1x1 crawl player box is only 0.65 tall, so [0, 65, 0] does NOT overlap them while [0, 64, 0] does.
        let (cmin, cmax) = player_box([0.5, 64.0, 0.5], TunnelSize::OneByOne);
        assert!(overlaps_block(cmin, cmax, [0, 64, 0]));
        assert!(!overlaps_block(cmin, cmax, [0, 65, 0]));
    }

    #[test]
    fn step_plan_handles_1x1_and_2x1_and_staircase() {
        let p2 = step_plan([0, 64, 0], Some([10, 64, 0]), [1, 0, 0], TunnelSize::TwoByOne);
        assert_eq!(p2.next_feet, [1, 64, 0]);
        assert_eq!(p2.dig, vec![[1, 65, 0], [1, 64, 0]]);

        let p1 = step_plan([0, 64, 0], Some([10, 64, 0]), [1, 0, 0], TunnelSize::OneByOne);
        assert_eq!(p1.next_feet, [1, 64, 0]);
        assert_eq!(p1.dig, vec![[1, 64, 0]]);

        let up1 = step_plan([0, 64, 0], Some([5, 67, 0]), [1, 0, 0], TunnelSize::OneByOne);
        assert_eq!(up1.dy, 1);
        assert_eq!(up1.next_feet, [1, 65, 0]);
        assert_eq!(up1.dig, vec![[0, 65, 0], [1, 65, 0]]);
    }

    #[test]
    fn tool_evaluation_enforces_durability_guard_and_repair_hysteresis() {
        let tools = vec![
            PickCandidate { slot: 0, durability: 30, max_durability: 1561, silk_touch: true, mending: true, efficiency: 5 },
            PickCandidate { slot: 1, durability: 800, max_durability: 1561, silk_touch: false, mending: true, efficiency: 5 },
        ];
        // Silk pick drops below 40 -> triggers StartRepair on slot 0.
        assert_eq!(
            evaluate_tools(&tools, true, 15, true, 40, 250, false),
            ToolAction::StartRepair { damaged_slot: 0 }
        );
        // Once slot 0 heals to 150 (< repair_to 250), hysteresis keeps repairing.
        let healing = vec![
            PickCandidate { slot: 0, durability: 150, max_durability: 1561, silk_touch: true, mending: true, efficiency: 5 },
            PickCandidate { slot: 1, durability: 800, max_durability: 1561, silk_touch: false, mending: true, efficiency: 5 },
        ];
        assert_eq!(
            evaluate_tools(&healing, true, 15, true, 40, 250, true),
            ToolAction::ContinueRepair { damaged_slot: 0 }
        );
        // Once slot 0 reaches 250, resumes normal digging with slot 0.
        let healed = vec![
            PickCandidate { slot: 0, durability: 250, max_durability: 1561, silk_touch: true, mending: true, efficiency: 5 },
            PickCandidate { slot: 1, durability: 800, max_durability: 1561, silk_touch: false, mending: true, efficiency: 5 },
        ];
        assert_eq!(
            evaluate_tools(&healed, true, 15, true, 40, 250, true),
            ToolAction::UseTool { slot: 0 }
        );
        // Without auto_repair and all tools <= min_durability -> StopLowDurability.
        let dying = vec![PickCandidate { slot: 0, durability: 10, max_durability: 1561, silk_touch: true, mending: true, efficiency: 5 }];
        assert_eq!(
            evaluate_tools(&dying, true, 15, false, 40, 250, false),
            ToolAction::StopLowDurability
        );
    }
}
