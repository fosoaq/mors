//! Stealth Tunnel: digs a 2x1 corridor (or a 1x1 one, crawled through) toward a Waypoint, coordinates, or straight ahead at a
//! locked altitude (ideal under the Nether bedrock ceiling), routing around lava, bedrock, caves
//! and falling ceilings with its own local A* planner. It works in segments: dig a stretch at a
//! run, run back to its start, then walk forward again putting every block back behind.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};

use crate::kit::{
    self, Align, BG, Ctx, DIM, Draw, ENTER, ESCAPE, Field, GOOD, INK, Look, Rect, S2, S3, SOFT, Scroll, Ui, bold,
    medium,
};
use crate::module::{Category, Info};
use crate::modules::waypoints;
use crate::registry::Registry;
use crate::setting::Setting;

pub mod run;

pub const ID: &str = "stealth_tunnel";

pub const TARGET_MODES: &[&str] = &["waypoint", "coords", "straight"];
pub const ALTITUDE_MODES: &[&str] = &["keep_y", "custom_y", "match_target"];
pub const TUNNEL_SIZES: &[&str] = &["2x1", "1x1"];
pub const ROTATION_MODES: &[&str] = &["smooth", "snap"];
pub const FALLBACKS: &[&str] = &["netherrack", "cobblestone", "cobbled_deepslate", "stone", "any"];
pub const HAZARD_MARKS: &[&str] = &["lava", "bedrock", "caves", "gravel", "no_silk"];

/// Cardinal horizontal directions: +X (east), -X (west), +Z (south), -Z (north).
pub const CARDINALS: [[i32; 3]; 4] = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];
/// Protocol face directions: 0=down, 1=up, 2=north(-Z), 3=south(+Z), 4=west(-X), 5=east(+X).
pub const DIRS6: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];

pub fn info() -> Info {
    Info::new(
        ID,
        "Stealth Tunnel",
        Category::Movement,
        "Digs a stretch of 2x1 tunnel (or a 1x1 crawl) at a run, runs back and walks through again putting every block back.",
    )
    .alias("stealth_miner")
    .alias("tunnel")
    .alias("secret_tunnel")
    // Destination
    .setting(
        Setting::choice("target_mode", "Target", TARGET_MODES, "waypoint")
            .help("Follow a Waypoint (with Nether 1:8 scaling), fixed coordinates, or straight ahead."),
    )
    .setting(
        Setting::text("waypoint", "Waypoint", "")
            .shown_when("target_mode", &["waypoint"])
            .help("Target waypoint name (.tunnel wp <name>, or click Pick below)."),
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
        Setting::int("target_z", "Target Z", 0, -30_000_000, 30_000_000)
            .shown_when("target_mode", &["coords"]),
    )
    .setting(
        Setting::int("target_y", "Target Y", 120, -64, 320)
            .shown_when("target_mode", &["coords"])
            .help("Only used when Altitude is set to match_target."),
    )
    // Size
    .setting(
        Setting::choice("tunnel_size", "Tunnel size", TUNNEL_SIZES, "2x1")
            .group("Tunnel")
            .help("2x1 walks upright. 1x1 crawls under a solid roof: slower without Swift Sneak, faster with Swift Sneak III, and gentler on the pickaxe. A carried trapdoor lets it down into the crawl."),
    )
    // Altitude
    .setting(
        Setting::choice("altitude", "Altitude", ALTITUDE_MODES, "keep_y")
            .group("Altitude")
            .help("keep_y stays at your starting Y (ignores waypoint Y); custom_y holds Custom Y; match_target reaches target Y."),
    )
    .setting(
        Setting::int("custom_y", "Custom Y", 120, -64, 320)
            .group("Altitude")
            .shown_when("altitude", &["custom_y"])
            .help("Target altitude to hold throughout the tunnel (e.g. 120 under Nether bedrock)."),
    )
    .setting(
        Setting::bool("vertical_detour", "Allow Y detour", true)
            .group("Altitude")
            .help("Temporarily dip 1-2 blocks if bedrock or lava completely blocks the locked height, then return."),
    )
    // Speed
    .setting(
        Setting::int("segment", "Segment length", 24, 2, 96)
            .group("Speed")
            .unit("blocks")
            .help("How far to dig before running back to seal. It also stops when the inventory can't take more."),
    )
    .setting(
        Setting::bool("sprint", "Sprint", true)
            .group("Speed")
            .help("Sprint while digging ahead and running back (sealing walks backward, which can't sprint)."),
    )
    .setting(
        Setting::int("dig_rate", "Blocks per tick", 2, 1, 4)
            .group("Speed")
            .help("Most instantly broken blocks in one tick. 2 keeps up with a sprint; 1 looks calmer."),
    )
    .setting(
        Setting::int("place_delay", "Place delay", 1, 0, 6)
            .group("Speed")
            .unit("ticks")
            .help("Ticks between placed blocks. 0 places two a tick."),
    )
    .setting(
        Setting::choice("rotation", "Camera turn", ROTATION_MODES, "smooth")
            .group("Speed")
            .help("Turn the camera smoothly or snap it onto each block."),
    )
    .setting(
        Setting::int("turn_speed", "Turn speed", 90, 20, 180)
            .group("Speed")
            .shown_when("rotation", &["smooth"])
            .unit("°/t")
            .help("Degrees per tick for smooth turns."),
    )
    // Stealth & Backfill
    .setting(
        Setting::bool("strict_stealth", "Strict stealth", true)
            .group("Stealth & Backfill")
            .help("Only backfill exact original/seed blocks; never substitute a fallback block or plug lava."),
    )
    .setting(
        Setting::bool("use_seed", "Verify by seed", true)
            .group("Stealth & Backfill")
            .help("Cross-check dug blocks against the world seed terrain when seed is known."),
    )
    .setting(
        Setting::bool("avoid_liquids", "Avoid lava/water", true)
            .group("Stealth & Backfill")
            .help("Keep a 1-block solid buffer around lava and water pockets so they are never exposed."),
    )
    .setting(
        Setting::bool("avoid_caves", "Avoid caves/air", true)
            .group("Stealth & Backfill")
            .help("Stay buried in solid rock and route around open caverns or drops."),
    )
    .setting(
        Setting::bool("avoid_falling", "Avoid gravel/sand", true)
            .group("Stealth & Backfill")
            .help("Never dig directly beneath falling blocks so collapses do not break terrain parity."),
    )
    .setting(
        Setting::bool("plug_liquids", "Emergency plug", false)
            .group("Stealth & Backfill")
            .shown_when("strict_stealth", &["off"])
            .help("Non-stealth only: seal exposed liquid pockets with Fallback block."),
    )
    .setting(
        Setting::choice("fallback_block", "Fallback block", FALLBACKS, "netherrack")
            .group("Stealth & Backfill")
            .shown_when("strict_stealth", &["off"])
            .help("Non-stealth only: block used if the exact original block is missing from inventory."),
    )
    // Protection & Repair
    .setting(
        Setting::bool("silk_touch", "Prefer Silk Touch", true)
            .group("Protection & Repair")
            .help("Prefer a Silk Touch pickaxe so ores, stone, and deepslate drop intact for exact backfill."),
    )
    .setting(
        Setting::int("min_durability", "Min durability", 15, 0, 500)
            .group("Protection & Repair")
            .help("Pause tunneling if no safe pickaxe stays above this durability."),
    )
    .setting(
        Setting::bool("auto_repair", "Auto repair (Mending)", true)
            .group("Protection & Repair")
            .help("Heal a damaged Mending pickaxe via XP bottles or carried Silk-Touch XP ores + non-Silk pickaxe."),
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
        Setting::bool("use_inventory_ores", "Use carried XP ore", true)
            .group("Protection & Repair")
            .shown_when("auto_repair", &["on"])
            .help("Place carried XP ore (e.g. nether quartz ore) inside the tunnel pocket and break with a non-Silk pickaxe (zero stealth trace)."),
    )
    .setting(
        Setting::bool("pause_on_damage", "Pause on damage", true)
            .group("Protection & Repair")
            .help("Immediately pause if health drops (lava, fire, mob)."),
    )
    .setting(
        Setting::int("min_free_slots", "Min free slots", 1, 0, 6)
            .group("Protection & Repair")
            .help("Stash to a shulker (or pause) if inventory has fewer empty slots so drops never get left trapped in walls."),
    )
    // Shulker Boxes
    .setting(
        Setting::bool("use_shulkers", "Use shulker boxes", true)
            .group("Shulker Boxes")
            .help("Place a carried shulker inside the empty tunnel pocket to stash overflow or restock, then break and verify pickup."),
    )
    .setting(
        Setting::bool("shulker_stash", "Stash overflow", true)
            .group("Shulker Boxes")
            .shown_when("use_shulkers", &["on"])
            .help("Move excess drops (quartz, extra blocks) into a shulker box when free inventory slots run low."),
    )
    .setting(
        Setting::bool("shulker_restock", "Restock supplies", true)
            .group("Shulker Boxes")
            .shown_when("use_shulkers", &["on"])
            .help("Pull XP bottles, XP ores, spare pickaxes, or missing backfill blocks from carried shulker boxes."),
    )
    // Visuals
    .setting(
        Setting::bool("render_path", "Show path", true)
            .group("Visuals")
            .help("The way ahead as a line and the destination, seen through walls."),
    )
    .setting(
        Setting::bool("render_backfill", "Show unsealed", true)
            .group("Visuals")
            .help("Outline the dug stretch that still has to be sealed."),
    )
    .setting(
        Setting::multi("hazard_marks", "Mark hazards", HAZARD_MARKS, &["lava", "caves", "gravel", "no_silk"])
            .group("Visuals")
            .help("Which blocks the route goes round are outlined near the path. Bedrock is off: under the Nether roof it is everywhere."),
    )
    .setting(
        Setting::bool("hud_status", "HUD status", true)
            .group("Visuals")
            .help("Show Stealth Tunnel in the HUD (position & fields are customizable in the HUD editor)."),
    )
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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AltitudeMode {
    KeepY,
    CustomY,
    MatchTarget,
}

impl AltitudeMode {
    pub fn from_choice(choice: &str) -> Self {
        match choice {
            "custom_y" => Self::CustomY,
            "match_target" => Self::MatchTarget,
            _ => Self::KeepY,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RotationMode {
    Smooth,
    Snap,
}

impl RotationMode {
    pub fn from_choice(choice: &str) -> Self {
        if choice == "snap" { Self::Snap } else { Self::Smooth }
    }
}

#[derive(Clone, Debug)]
pub struct Settings {
    /// 1x1: one block high, crawling.
    pub crawl: bool,
    pub target_mode: TargetMode,
    pub waypoint: String,
    pub target_coords: [i32; 3],
    pub altitude: AltitudeMode,
    pub custom_y: i32,
    pub vertical_detour: bool,
    pub strict_stealth: bool,
    pub use_seed: bool,
    pub segment: usize,
    pub sprint: bool,
    pub dig_rate: usize,
    pub place_delay: u32,
    pub rotation: RotationMode,
    pub turn_speed: f32,
    pub avoid_liquids: bool,
    pub avoid_caves: bool,
    pub avoid_falling: bool,
    pub plug_liquids: bool,
    pub fallback_block: String,
    pub silk_touch: bool,
    pub min_durability: u32,
    pub auto_repair: bool,
    pub repair_below: u32,
    pub repair_to: u32,
    pub use_xp_bottles: bool,
    pub use_inventory_ores: bool,
    pub pause_on_damage: bool,
    pub min_free_slots: usize,
    pub use_shulkers: bool,
    pub shulker_stash: bool,
    pub shulker_restock: bool,
    pub hud_status: bool,
}

impl Settings {
    pub fn from(r: &Registry) -> Self {
        let min_durability = r.int(ID, "min_durability").max(0) as u32;
        let repair_below = r.int(ID, "repair_below").max(1) as u32;
        let repair_to = (r.int(ID, "repair_to").max(1) as u32).max(repair_below);
        let strict_stealth = r.bool(ID, "strict_stealth");
        Self {
            crawl: r.choice(ID, "tunnel_size") == "1x1",
            target_mode: TargetMode::from_choice(r.choice(ID, "target_mode")),
            waypoint: r.text(ID, "waypoint").trim().to_owned(),
            target_coords: [r.int(ID, "target_x") as i32, r.int(ID, "target_y") as i32, r.int(ID, "target_z") as i32],
            altitude: AltitudeMode::from_choice(r.choice(ID, "altitude")),
            custom_y: r.int(ID, "custom_y").clamp(-64, 320) as i32,
            vertical_detour: r.bool(ID, "vertical_detour"),
            strict_stealth,
            use_seed: r.bool(ID, "use_seed"),
            segment: r.int(ID, "segment").clamp(2, 96) as usize,
            sprint: r.bool(ID, "sprint"),
            dig_rate: r.int(ID, "dig_rate").clamp(1, 4) as usize,
            place_delay: r.int(ID, "place_delay").clamp(0, 6) as u32,
            rotation: RotationMode::from_choice(r.choice(ID, "rotation")),
            turn_speed: r.int(ID, "turn_speed").clamp(20, 180) as f32,
            avoid_liquids: r.bool(ID, "avoid_liquids"),
            avoid_caves: r.bool(ID, "avoid_caves"),
            avoid_falling: r.bool(ID, "avoid_falling"),
            plug_liquids: !strict_stealth && r.bool(ID, "plug_liquids"),
            fallback_block: r.choice(ID, "fallback_block").to_owned(),
            silk_touch: r.bool(ID, "silk_touch"),
            min_durability,
            auto_repair: r.bool(ID, "auto_repair"),
            repair_below,
            repair_to,
            use_xp_bottles: r.bool(ID, "use_xp_bottles"),
            use_inventory_ores: r.bool(ID, "use_inventory_ores"),
            pause_on_damage: r.bool(ID, "pause_on_damage"),
            min_free_slots: r.int(ID, "min_free_slots").clamp(0, 6) as usize,
            use_shulkers: r.bool(ID, "use_shulkers"),
            shulker_stash: r.bool(ID, "use_shulkers") && r.bool(ID, "shulker_stash"),
            shulker_restock: r.bool(ID, "use_shulkers") && r.bool(ID, "shulker_restock"),
            hud_status: r.bool(ID, "hud_status"),
        }
    }
}

// -----------------------------------------------------------------------------
// The blocks to put back
// -----------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BackfillStatus {
    Pending,
    AwaitingConfirm { sent_tick: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackfillEntry {
    pub pos: [i32; 3],
    pub expected_block: String,
    pub expected_axis: Option<String>,
    pub tick_dug: u64,
    pub seeded: bool,
    pub status: BackfillStatus,
    pub attempts: u8,
    /// The index on the segment's trail up to which this cell is walked through: it may be
    /// sealed once the player is past it.
    pub step: usize,
    /// Ticks spent waiting because a mob stood in the cell (the server never puts a block into one).
    pub mob_wait: u32,
}

pub const DEFAULT_MAX_ENTRIES: usize = 1024;
pub const CONFIRM_TIMEOUT_TICKS: u64 = 12;
pub const MAX_BACKFILL_ATTEMPTS: u8 = 8;
/// How long a block waits for a mob to leave its cell before the tunnel pauses (15 seconds).
pub const MOB_WAIT_TICKS: u32 = 300;
/// How far past a mob's box it still counts as standing in the cell: the position the client knows
/// is a tick or two behind the server's.
pub const MOB_MARGIN: f64 = 0.15;

/// Why a block cannot be put back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub pos: [i32; 3],
    /// A mob stands in the cell (or did until just now): that is what the server refuses over.
    pub by_mob: bool,
}

impl Refusal {
    /// The pause text: says what is in the way, not only that the server said no.
    pub fn text(&self) -> String {
        let [x, y, z] = self.pos;
        let (xs, ys, zs) = (x.to_string(), y.to_string(), z.to_string());
        if self.by_mob {
            crate::lang::trf(
                "Stealth Tunnel paused: a mob stands in the way of sealing {x} {y} {z}",
                &[("x", &xs), ("y", &ys), ("z", &zs)],
            )
        } else {
            crate::lang::trf(
                "Stealth Tunnel paused: server refused backfill at {x} {y} {z} after retries",
                &[("x", &xs), ("y", &ys), ("z", &zs)],
            )
        }
    }
}

/// The box of a mob standing at `feet`, widened by [`MOB_MARGIN`].
pub fn mob_box(feet: [f64; 3], width: f64, height: f64) -> ([f64; 3], [f64; 3]) {
    let hw = width * 0.5 + MOB_MARGIN;
    ([feet[0] - hw, feet[1] - MOB_MARGIN, feet[2] - hw], [feet[0] + hw, feet[1] + height + MOB_MARGIN, feet[2] + hw])
}

/// Whether a mob of this size standing at `feet` is in the block cell `pos`.
pub fn mob_in_cell(feet: [f64; 3], width: f64, height: f64, pos: [i32; 3]) -> bool {
    let (lo, hi) = mob_box(feet, width, height);
    overlaps_block(lo, hi, pos)
}
/// Maximum reach for placing backfill blocks.
pub const BACKFILL_REACH: f64 = 4.45;
/// While an unsealed block behind is farther than this, the walk on waits.
pub const HOLD_REACH: f64 = 3.8;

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

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// No room for another column's blocks: the segment ends here (nothing is ever dropped).
    pub fn is_full(&self) -> bool {
        self.entries.len() + 8 > self.max_entries
    }

    pub fn contains(&self, pos: [i32; 3]) -> bool {
        self.entries.iter().any(|e| e.pos == pos)
    }

    /// Returns `true` if a brand-new position was inserted.
    pub fn record(
        &mut self,
        pos: [i32; 3],
        expected_block: String,
        expected_axis: Option<String>,
        tick_dug: u64,
        seeded: bool,
        step: usize,
    ) -> bool {
        if !is_restorable_block(&expected_block) {
            return false;
        }
        if let Some(existing) = self.entries.iter_mut().find(|e| e.pos == pos) {
            if seeded && !existing.seeded {
                existing.expected_block = expected_block;
                if expected_axis.is_some() {
                    existing.expected_axis = expected_axis;
                }
                existing.seeded = true;
            }
            existing.tick_dug = existing.tick_dug.min(tick_dug);
            existing.step = existing.step.max(step);
            return false;
        }
        if self.entries.len() >= self.max_entries {
            return false;
        }
        self.entries.push(BackfillEntry {
            pos,
            expected_block,
            expected_axis,
            tick_dug,
            seeded,
            status: BackfillStatus::Pending,
            attempts: 0,
            step,
            mob_wait: 0,
        });
        true
    }

    /// The trail walks through `pos` again at `step`: it stays open until the player is past.
    pub fn keep_open(&mut self, pos: [i32; 3], step: usize) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.pos == pos) {
            e.step = e.step.max(step);
        }
    }

    /// A new segment starts where the player stands: what is still open belongs to its start.
    pub fn restart(&mut self) {
        for e in &mut self.entries {
            e.step = 0;
        }
    }

    /// Removes `pos` ONLY once the world confirms the block is solid. Returns true if it was queued.
    pub fn mark_confirmed(&mut self, pos: [i32; 3]) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| e.pos != pos);
        self.entries.len() < before
    }

    pub fn mark_sent(&mut self, pos: [i32; 3], tick_now: u64) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.pos == pos) {
            e.status = BackfillStatus::AwaitingConfirm { sent_tick: tick_now };
        }
    }

    /// Resets any `AwaitingConfirm` entry whose confirmation timed out so it gets retried.
    pub fn reset_stale_pending(&mut self, tick_now: u64, timeout: u64) {
        for e in &mut self.entries {
            if let BackfillStatus::AwaitingConfirm { sent_tick } = e.status
                && tick_now.saturating_sub(sent_tick) >= timeout
            {
                e.status = BackfillStatus::Pending;
                e.attempts = e.attempts.saturating_add(1);
            }
        }
    }

    /// A mob stands in `pos`: its block is held back this tick instead of being sent to a server that
    /// would refuse it (and a refusal would count as an attempt).
    pub fn wait_for_mob(&mut self, pos: [i32; 3]) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.pos == pos) {
            e.mob_wait = e.mob_wait.saturating_add(1);
        }
    }

    /// The cell is clear: a mob that comes later gets a fresh wait.
    pub fn mob_left(&mut self, pos: [i32; 3]) {
        if let Some(e) = self.entries.iter_mut().find(|e| e.pos == pos) {
            e.mob_wait = 0;
        }
    }

    /// The first block that cannot be put back: it waited out a mob, or the server refused it too
    /// often (`mob_near` tells whether a mob stands by the cell, which is the likely reason).
    pub fn refused(&self, mob_near: impl Fn([i32; 3]) -> bool) -> Option<Refusal> {
        self.entries.iter().find_map(|e| {
            let waited = e.mob_wait > MOB_WAIT_TICKS;
            (waited || e.attempts >= MAX_BACKFILL_ATTEMPTS)
                .then(|| Refusal { pos: e.pos, by_mob: waited || mob_near(e.pos) })
        })
    }

    /// The lowest trail index with a cell still open.
    pub fn first_step(&self) -> Option<usize> {
        self.entries.iter().map(|e| e.step).min()
    }

    /// The cells the player, at trail index `at`, is past: farthest back first, feet before head.
    pub fn behind(&self, at: usize) -> Vec<&BackfillEntry> {
        let mut out: Vec<&BackfillEntry> = self.entries.iter().filter(|e| e.step < at).collect();
        out.sort_by_key(|e| (e.step, e.pos[1]));
        out
    }

    /// What a tunnel ending at trail index `at` still has to seal: the cells behind, and any other
    /// open cell outside the column the player stands in (a stretch just started has nothing behind).
    pub fn left_open(&self, at: usize, feet: [i32; 3]) -> Vec<&BackfillEntry> {
        let mut out: Vec<&BackfillEntry> =
            self.entries.iter().filter(|e| e.step < at || e.pos[0] != feet[0] || e.pos[2] != feet[2]).collect();
        out.sort_by_key(|e| (e.step, e.pos[1]));
        out
    }

    /// How far the farthest cell behind is from the eye.
    pub fn farthest_behind(&self, at: usize, eye: [f64; 3]) -> f64 {
        self.entries.iter().filter(|e| e.step < at).map(|e| dist_sq_block(eye, e.pos)).fold(0.0, f64::max).sqrt()
    }

    /// `behind` that can be placed now: in reach and clear of where the player just was.
    pub fn eligible(&self, at: usize, history: &[[f64; 3]], eye: [f64; 3]) -> Vec<&BackfillEntry> {
        let max_sq = BACKFILL_REACH * BACKFILL_REACH;
        self.behind(at)
            .into_iter()
            .filter(|e| dist_sq_block(eye, e.pos) <= max_sq && !overlaps_any_player_pos(history, e.pos))
            .collect()
    }
}

/// The cells beside `feet` that can be dug out to make room for an XP ore when none is open (a
/// tunnel's start): best first. Never the one straight `ahead` (that is the tunnel's own way), feet
/// height before head height, the sides before the cell behind.
pub fn pocket_candidates(feet: [i32; 3], ahead: [i32; 3]) -> Vec<[i32; 3]> {
    let side = [-ahead[2], 0, ahead[0]];
    let dirs = [side, [-side[0], 0, -side[2]], [-ahead[0], 0, -ahead[2]]];
    let mut out = Vec::new();
    for dy in [0, 1] {
        for d in dirs {
            if d != [0, 0, 0] {
                out.push([feet[0] + d[0], feet[1] + dy, feet[2] + d[2]]);
            }
        }
    }
    out
}

pub fn player_box(feet: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    // The body is 0.3 from its middle; a little over, as the server is a tick behind.
    let hw = 0.33;
    ([feet[0] - hw, feet[1] - 0.05, feet[2] - hw], [feet[0] + hw, feet[1] + 1.88, feet[2] + hw])
}

/// The box of a crawling player, a little over the 0.6 of its height as the server is a tick behind.
pub fn crawl_box(feet: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let hw = 0.33;
    ([feet[0] - hw, feet[1] - 0.05, feet[2] - hw], [feet[0] + hw, feet[1] + 0.65, feet[2] + hw])
}

/// Whether the body, standing or crawling, was in `pos` at any of the positions in `history`.
pub fn overlaps_any_body(history: &[[f64; 3]], pos: [i32; 3], crawling: bool) -> bool {
    history.iter().any(|&p| {
        let (lo, hi) = if crawling { crawl_box(p) } else { player_box(p) };
        overlaps_block(lo, hi, pos)
    })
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

pub fn overlaps_any_player_pos(history: &[[f64; 3]], pos: [i32; 3]) -> bool {
    history.iter().any(|&p| {
        let (lo, hi) = player_box(p);
        overlaps_block(lo, hi, pos)
    })
}

pub fn dist_sq_block(eye: [f64; 3], p: [i32; 3]) -> f64 {
    let dx = f64::from(p[0]) + 0.5 - eye[0];
    let dy = f64::from(p[1]) + 0.5 - eye[1];
    let dz = f64::from(p[2]) + 0.5 - eye[2];
    dx * dx + dy * dy + dz * dz
}

// -----------------------------------------------------------------------------
// Visual State Machine & Module State
// -----------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HazardKind {
    Liquid,
    Bedrock,
    Cave,
    Falling,
    Unrestorable,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hazard {
    pub pos: [i32; 3],
    pub kind: HazardKind,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ShulkerPurpose {
    StashOverflow,
    RestockRepair,
    RestockBlock(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShulkerStage {
    /// 1x1: the cell above the spot is dug out first, so the lid has air to open into.
    Clear,
    Place,
    WaitPlaced {
        sent_tick: u64,
    },
    Open {
        attempts: u8,
        last_click: u64,
    },
    Transfer {
        cooldown: u8,
        moved: u32,
    },
    Close {
        wait_ticks: u8,
    },
    Break,
    VerifyPickup {
        wait_ticks: u8,
    },
}

#[derive(Clone, Debug)]
pub struct ShulkerSession {
    pub purpose: ShulkerPurpose,
    pub stage: ShulkerStage,
    pub spot: [i32; 3],
    pub shulker_slot: usize,
    pub shulkers_before: usize,
    pub moved_any: bool,
}

/// Where the way down into the crawl is: the standing player goes into a cell under a solid roof, which
/// no upright body fits into. A trapdoor lies in the cell's head: set there open, walked under, closed
/// over the player's head (the pose becomes crawling), and broken and picked up again once the player
/// has crawled on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GateStage {
    /// Dig the cell's head out, so the trapdoor has a place.
    Dig,
    Place,
    Open,
    /// Walk in under it.
    Enter,
    Close,
    /// Crawling on, with the trapdoor still up.
    Leave,
    Break,
    /// Pick it up from the floor.
    Collect,
}

#[derive(Clone, Debug)]
pub struct Gate {
    /// The trail index of the cell to crawl into.
    pub index: usize,
    /// The trail index of the cell the player stands in: next to `index`, on either side (the way
    /// back through the tunnel needs the way down too).
    pub from: usize,
    pub cell: [i32; 3],
    /// The cell's head, where the trapdoor lies.
    pub trap: [i32; 3],
    pub stage: GateStage,
    /// Ticks spent in this stage.
    pub waited: u32,
    /// Trapdoors carried when it began: the way to tell the one set down is back.
    pub carried: u32,
    /// The index in [`DIRS6`] of the wall the trapdoor is set against, once it is chosen: the open
    /// panel lies along it, so the body keeps clear of that side.
    pub wall: Option<usize>,
}

impl Gate {
    pub fn new(index: usize, from: usize, cell: [i32; 3], carried: u32) -> Self {
        Self {
            index,
            from,
            cell,
            trap: [cell[0], cell[1] + 1, cell[2]],
            stage: GateStage::Dig,
            waited: 0,
            carried,
            wall: None,
        }
    }

    pub fn to(&mut self, stage: GateStage) {
        self.stage = stage;
        self.waited = 0;
    }
}

/// A trapdoor that can be opened by hand (an iron one cannot).
pub fn is_crawl_trapdoor(item: &str) -> bool {
    let short = item.strip_prefix("minecraft:").unwrap_or(item);
    short.ends_with("_trapdoor") && short != "iron_trapdoor"
}

/// The wall a trapdoor in `trap` is set against: the index in [`DIRS6`] of its solid side
/// neighbour, the one straight on from `from` through `cell` first, then the sides. Never the side the
/// player comes from.
pub fn gate_wall(from: [i32; 3], cell: [i32; 3], solid: impl Fn([i32; 3]) -> bool) -> Option<usize> {
    let trap = [cell[0], cell[1] + 1, cell[2]];
    let ahead = [cell[0] - from[0], 0, cell[2] - from[2]];
    let ahead_i = (2..6).find(|&i| DIRS6[i] == ahead);
    let order = ahead_i.into_iter().chain((2..6).filter(|&i| Some(i) != ahead_i));
    order
        .filter(|&i| DIRS6[i] != [from[0] - cell[0], 0, from[2] - cell[2]])
        .find(|&i| solid([trap[0] + DIRS6[i][0], trap[1], trap[2] + DIRS6[i][2]]))
}

/// Where a segment is: digging ahead, running back to its start, or walking through again and
/// putting the blocks back.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Stage {
    #[default]
    Dig,
    Return,
    Seal,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Phase {
    #[default]
    Idle,
    Digging,
    Returning,
    Sealing,
    Collecting,
    Repairing,
    Shulker,
    Paused,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Digging => "Digging",
            Self::Returning => "Running back",
            Self::Sealing => "Sealing",
            Self::Collecting => "Picking up",
            Self::Repairing => "Repairing Mending",
            Self::Shulker => "Using shulker",
            Self::Paused => "Paused",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub backfill: BackfillQueue,
    pub phase: Phase,
    pub stage: Stage,
    /// The segment's feet cells: where it started, then every step dug.
    pub trail: Vec<[i32; 3]>,
    /// The segment before this one: the way on never leads back along it.
    pub walked_before: Vec<[i32; 3]>,
    /// The target changed since this segment began, so the next one may go back along it.
    pub retargeted: bool,
    /// The index on the trail the player is at.
    pub at: usize,
    /// The keys held this tick.
    pub keys: run::Keys,
    pub path: Vec<[i32; 3]>,
    pub hazards: Vec<Hazard>,
    pub locked_y: Option<i32>,
    pub last_dim: Option<String>,
    pub straight_dir: Option<[i32; 3]>,
    pub last_dir_idx: u8,
    pub player_history: Vec<[f64; 3]>,
    pub dig_progress: Option<([i32; 3], f32)>,
    pub goal: Option<[i32; 3]>,
    pub repairing: bool,
    pub repair_origin_slot: Option<usize>,
    /// What the off hand held before the pickaxe went in for Mending (`None`: it was empty).
    pub repair_prev_offhand: Option<String>,
    pub repair_ore_pos: Option<[i32; 3]>,
    pub repair_wait: u8,
    pub shulker: Option<ShulkerSession>,
    /// 1x1: the way down into the crawl being made.
    pub gate: Option<Gate>,
    pub shulker_cooldown: u32,
    pub xp_throw_cooldown: u32,
    pub aim_settled: bool,
    /// Ticks until the next block may be placed.
    pub place_wait: u32,
    /// Ticks a block to put back has been missing from the inventory.
    pub missing_ticks: u32,
    pub still_ticks: u32,
    /// Inventory room left for this stretch's drops, counted down from where it began.
    pub room: Option<run::Room>,
    /// The trail index where a dug block came back, and how often in a row.
    pub refused: (usize, u32),
    pub last_pos: [f64; 3],
    /// End this segment now, seal it, then turn the module off (`.tunnel seal`).
    pub wrap_up: bool,
    pub last_health: Option<f32>,
    pub ticks_since_replan: u32,
    pub tick_counter: u64,
    pub blocks_dug: u64,
    pub blocks_backfilled: u64,
    pub status: String,
    pub pause_reason: Option<String>,
    pub notified_key: String,
    pub hud_target_label: String,
    pub hud_dist_blocks: Option<f64>,
    pub hud_tool_dur: Option<(u32, u32)>,
    /// Steps dug of the segment's length.
    pub hud_segment: (usize, usize),
}

impl State {
    pub fn reset_motion(&mut self) {
        self.keys = run::Keys::default();
        self.dig_progress = None;
        self.aim_settled = false;
        self.still_ticks = 0;
    }

    pub fn push_player_pos(&mut self, pos: [f64; 3]) {
        self.player_history.push(pos);
        while self.player_history.len() > 3 {
            self.player_history.remove(0);
        }
    }

    /// Starts a segment at `feet`, keeping what is still open.
    pub fn new_segment(&mut self, feet: [i32; 3]) {
        self.backfill.restart();
        let walked = std::mem::replace(&mut self.trail, vec![feet]);
        self.walked_before = if std::mem::take(&mut self.retargeted) { Vec::new() } else { walked };
        self.at = 0;
        self.stage = Stage::Dig;
        self.path.clear();
        self.missing_ticks = 0;
        self.room = None;
    }

    /// The cells the way has been through; see [`doubles_back`].
    pub fn walked(&self) -> HashSet<[i32; 3]> {
        self.trail.iter().chain(&self.walked_before).copied().collect()
    }

    /// The destination changed: the planned way is dropped and may now lead back.
    pub fn retarget(&mut self) {
        self.path.clear();
        self.walked_before.clear();
        self.retargeted = true;
    }

    /// Everything back to the start, the queue too (the game side says what was left open).
    pub fn reset_all(&mut self) {
        let tick_counter = self.tick_counter;
        *self = Self { tick_counter, ..Self::default() };
    }
}

/// The inventory slot (0..36, hotbar first) the pickaxe in the off hand goes back to, so the off hand
/// ends as it was before the repair: holding `prev` again, or empty when it was empty. `origin` is the
/// slot the pickaxe came from. A swap with a slot that holds something else would put that into the off
/// hand (the first free hotbar slot is where a block to seal with ends up while the pickaxe is away), so
/// the slot must hold `prev`, or be empty when `prev` is gone or never was. `None`: no such slot.
pub fn offhand_return_slot(origin: Option<usize>, prev: Option<&str>, slots: &[Option<&str>]) -> Option<usize> {
    let origin = origin.filter(|&i| i < slots.len());
    if let Some(prev) = prev {
        let holds = |i: usize| slots[i] == Some(prev);
        if let Some(o) = origin.filter(|&o| holds(o)) {
            return Some(o);
        }
        if let Some(i) = (0..slots.len()).find(|&i| holds(i)) {
            return Some(i);
        }
    }
    if let Some(o) = origin.filter(|&o| slots[o].is_none()) {
        return Some(o);
    }
    (0..slots.len()).find(|&i| slots[i].is_none())
}

// -----------------------------------------------------------------------------
// Local A* Corridor Pathfinder
// -----------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CellKind {
    Unloaded,
    Air,
    Solid { dig_cost: u32, falling: bool, unrestorable: bool },
    Liquid,
    Unbreakable,
}

#[derive(Clone, Copy, Debug)]
pub struct PlanConfig {
    /// 1x1: a corridor of feet cells under a solid roof, crawled through.
    pub crawl: bool,
    pub locked_y: i32,
    pub match_target_y: bool,
    pub vertical_detour: bool,
    pub strict_stealth: bool,
    pub avoid_liquids: bool,
    pub avoid_caves: bool,
    pub avoid_falling: bool,
    pub min_y: i32,
    pub max_y: i32,
    pub horizon: i32,
    pub max_expansions: usize,
}

impl Default for PlanConfig {
    fn default() -> Self {
        Self {
            crawl: false,
            locked_y: 120,
            match_target_y: false,
            vertical_detour: true,
            strict_stealth: true,
            avoid_liquids: true,
            avoid_caves: true,
            avoid_falling: true,
            min_y: -60,
            max_y: 318,
            horizon: 24,
            max_expansions: 3500,
        }
    }
}

#[derive(Clone, Debug)]
pub struct PlanResult {
    /// Ordered sequence of feet positions starting with the FIRST step after `start`.
    pub steps: Vec<[i32; 3]>,
    /// True if `steps` ends at the actual destination (within goal tolerance).
    pub reaches_goal: bool,
    /// Detected hazards adjacent to evaluated cells (for 3D overlay).
    pub hazards: Vec<Hazard>,
}

#[derive(Clone, Copy, Eq, PartialEq)]
struct HeapNode {
    f: u32,
    g: u32,
    pos: [i32; 3],
    dir: u8,
}

impl Ord for HeapNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other.f.cmp(&self.f).then_with(|| other.g.cmp(&self.g))
    }
}

impl PartialOrd for HeapNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn push_hazard(hazards: &mut Vec<Hazard>, seen: &mut HashSet<[i32; 3]>, pos: [i32; 3], kind: HazardKind) {
    // Each kind has its own room, so a roof of bedrock doesn't crowd the lava out.
    if hazards.iter().filter(|h| h.kind == kind).count() < 64 && seen.insert(pos) {
        hazards.push(Hazard { pos, kind });
    }
}

/// Checks whether a single cell `p` can be dug/traversed safely as part of a 2x1 tunnel,
/// checking its 6-neighbors for liquids when `avoid_liquids` is on.
fn cell_dig_cost(
    p: [i32; 3],
    is_own_tunnel: bool,
    cfg: &PlanConfig,
    world: &impl Fn([i32; 3]) -> CellKind,
    hazards: &mut Vec<Hazard>,
    seen_haz: &mut HashSet<[i32; 3]>,
) -> Option<u32> {
    if p[1] < cfg.min_y || p[1] > cfg.max_y {
        return None;
    }
    let kind = world(p);
    let mut cost = match kind {
        CellKind::Unloaded => return None,
        CellKind::Unbreakable => {
            push_hazard(hazards, seen_haz, p, HazardKind::Bedrock);
            return None;
        }
        CellKind::Liquid => {
            push_hazard(hazards, seen_haz, p, HazardKind::Liquid);
            return None;
        }
        CellKind::Air => {
            if cfg.avoid_caves && !is_own_tunnel {
                push_hazard(hazards, seen_haz, p, HazardKind::Cave);
                return None;
            }
            4
        }
        CellKind::Solid { dig_cost, falling, unrestorable } => {
            if cfg.strict_stealth && unrestorable {
                push_hazard(hazards, seen_haz, p, HazardKind::Unrestorable);
                return None;
            }
            let mut c = dig_cost;
            if falling && cfg.avoid_falling {
                // Allow stepping through a single gravel block only at very high cost if no ceiling gravel,
                // or reject if strict stealth marked it unrestorable above.
                c += 90;
            }
            c
        }
    };

    // 6-neighbor liquid safety buffer: NEVER expose lava or water!
    if cfg.avoid_liquids {
        for d in DIRS6 {
            let nb = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
            if matches!(world(nb), CellKind::Liquid) {
                push_hazard(hazards, seen_haz, nb, HazardKind::Liquid);
                return None;
            }
        }
    }

    // Slight preference to stay 1 block deeper inside solid rock rather than grazing cave walls.
    if cfg.avoid_caves && !is_own_tunnel {
        for d in CARDINALS {
            let nb = [p[0] + d[0], p[1], p[2] + d[2]];
            if matches!(world(nb), CellKind::Air) {
                cost += 12;
            }
        }
    }

    Some(cost)
}

/// Evaluates standing column `feet` (occupying `feet` and `feet + (0,1,0)`) plus floor & ceiling.
fn evaluate_column(
    feet: [i32; 3],
    own_cells: &HashSet<[i32; 3]>,
    cfg: &PlanConfig,
    world: &impl Fn([i32; 3]) -> CellKind,
    hazards: &mut Vec<Hazard>,
    seen_haz: &mut HashSet<[i32; 3]>,
) -> Option<u32> {
    let head = [feet[0], feet[1] + 1, feet[2]];
    let floor = [feet[0], feet[1] - 1, feet[2]];
    let ceil = [feet[0], feet[1] + 2, feet[2]];

    // Must have a solid or unbreakable floor beneath `feet` (never walk off a ledge or onto liquid).
    match world(floor) {
        CellKind::Solid { .. } | CellKind::Unbreakable => {}
        CellKind::Liquid => {
            push_hazard(hazards, seen_haz, floor, HazardKind::Liquid);
            return None;
        }
        CellKind::Air => {
            push_hazard(hazards, seen_haz, floor, HazardKind::Cave);
            return None;
        }
        CellKind::Unloaded => return None,
    }

    // Ceiling directly above head: forbid falling blocks (gravel/sand) or liquid above head.
    match world(ceil) {
        CellKind::Liquid if cfg.avoid_liquids => {
            push_hazard(hazards, seen_haz, ceil, HazardKind::Liquid);
            return None;
        }
        CellKind::Solid { falling: true, .. } if cfg.avoid_falling => {
            push_hazard(hazards, seen_haz, ceil, HazardKind::Falling);
            return None;
        }
        CellKind::Unloaded => return None,
        _ => {}
    }

    let c_feet = cell_dig_cost(feet, own_cells.contains(&feet), cfg, world, hazards, seen_haz)?;
    let c_head = cell_dig_cost(head, own_cells.contains(&head), cfg, world, hazards, seen_haz)?;

    Some(c_feet + c_head)
}

/// What lies above a crawl cell's feet: the roof that keeps the player prone. It stays untouched
/// when it is solid; anything that falls, flows or is open would not hold the pose (or would drop
/// into the tunnel the moment the cell below is dug).
fn roof_ok(
    roof: [i32; 3],
    cfg: &PlanConfig,
    world: &impl Fn([i32; 3]) -> CellKind,
    hazards: &mut Vec<Hazard>,
    seen_haz: &mut HashSet<[i32; 3]>,
) -> bool {
    match world(roof) {
        CellKind::Solid { falling: true, .. } => {
            push_hazard(hazards, seen_haz, roof, HazardKind::Falling);
            false
        }
        CellKind::Solid { .. } | CellKind::Unbreakable => true,
        CellKind::Liquid => {
            push_hazard(hazards, seen_haz, roof, HazardKind::Liquid);
            false
        }
        CellKind::Air => {
            if cfg.avoid_caves {
                push_hazard(hazards, seen_haz, roof, HazardKind::Cave);
            }
            false
        }
        CellKind::Unloaded => false,
    }
}

/// The cost of a crawl cell at `feet`: a solid floor, a solid roof, and the cell itself dug. With
/// `dug_above` cells above the feet dug too (a step: the player stands there) the roof is the cell
/// above those.
fn evaluate_crawl_column(
    feet: [i32; 3],
    dug_above: i32,
    own_cells: &HashSet<[i32; 3]>,
    cfg: &PlanConfig,
    world: &impl Fn([i32; 3]) -> CellKind,
    hazards: &mut Vec<Hazard>,
    seen_haz: &mut HashSet<[i32; 3]>,
) -> Option<u32> {
    let floor = [feet[0], feet[1] - 1, feet[2]];
    match world(floor) {
        CellKind::Solid { .. } | CellKind::Unbreakable => {}
        CellKind::Liquid => {
            push_hazard(hazards, seen_haz, floor, HazardKind::Liquid);
            return None;
        }
        CellKind::Air => {
            push_hazard(hazards, seen_haz, floor, HazardKind::Cave);
            return None;
        }
        CellKind::Unloaded => return None,
    }
    if !roof_ok([feet[0], feet[1] + 1 + dug_above, feet[2]], cfg, world, hazards, seen_haz) {
        return None;
    }
    let mut cost = 0;
    for k in 0..=dug_above {
        let c = [feet[0], feet[1] + k, feet[2]];
        cost += cell_dig_cost(c, own_cells.contains(&c), cfg, world, hazards, seen_haz)?;
    }
    Some(cost)
}

/// The cost of moving from `cur` to `next` (`dy` higher) in crawl mode, or `None` when the step
/// cannot be dug and walked safely. A step up stands the player up in a cell with two more dug above
/// it, to jump from, and the cell after it has its head dug; a step down is a doorway of two at the old
/// height over the new cell. These stand-up cells are put back like all the others.
#[allow(clippy::too_many_arguments)]
fn crawl_step_cost(
    cur: [i32; 3],
    next: [i32; 3],
    dy: i32,
    own_cells: &HashSet<[i32; 3]>,
    cfg: &PlanConfig,
    world: &impl Fn([i32; 3]) -> CellKind,
    hazards: &mut Vec<Hazard>,
    seen_haz: &mut HashSet<[i32; 3]>,
) -> Option<u32> {
    // Up: the new cell's head is dug (the player stands in it); down: two over it (the way back up
    // is a jump).
    let dug_above = match dy {
        1 => 1,
        -1 => 2,
        _ => 0,
    };
    let mut cost = evaluate_crawl_column(next, dug_above, own_cells, cfg, world, hazards, seen_haz)?;
    if dy == 1 {
        // The old cell gets two more dug above its feet (the player stands up there and jumps); the
        // roof over them must hold.
        for k in 1..=2 {
            let c = [cur[0], cur[1] + k, cur[2]];
            cost += cell_dig_cost(c, own_cells.contains(&c), cfg, world, hazards, seen_haz)?;
        }
        if !roof_ok([cur[0], cur[1] + 3, cur[2]], cfg, world, hazards, seen_haz) {
            return None;
        }
        cost += 40;
    } else if dy == -1 {
        cost += 20;
    }
    Some(cost)
}

fn heuristic(pos: [i32; 3], goal: [i32; 3], cfg: &PlanConfig) -> u32 {
    let horiz = ((goal[0] - pos[0]).abs() + (goal[2] - pos[2]).abs()) as u32;
    let target_y = if cfg.match_target_y { goal[1] } else { cfg.locked_y };
    let vert = (target_y - pos[1]).unsigned_abs();
    horiz * 20 + vert * 50
}

fn progress_score(pos: [i32; 3], goal: [i32; 3], cfg: &PlanConfig) -> i64 {
    let dx = i64::from(goal[0] - pos[0]);
    let dz = i64::from(goal[2] - pos[2]);
    let target_y = if cfg.match_target_y { goal[1] } else { cfg.locked_y };
    let dy = i64::from(target_y - pos[1]).abs();
    // Minimize distance to goal, with strong preference for returning to target_y.
    (dx.abs() + dz.abs()) * 100 + dy * 250
}

/// Whether a step onto `next` leads back into a column of the `walked` cells, at a height where
/// the two share a block or a floor. Such a way can't be walked: the player is taken for the
/// earlier cell, or the floor under it is dug out, and the stretch never ends.
pub fn doubles_back(walked: &HashSet<[i32; 3]>, next: [i32; 3]) -> bool {
    (-1..=2).any(|dy| walked.contains(&[next[0], next[1] + dy, next[2]]))
}

/// Plans a safe, stealthy 2x1 corridor from `start` toward `goal` inside a local sliding horizon.
pub fn plan_corridor(
    start: [i32; 3],
    start_dir: u8,
    goal: [i32; 3],
    own_cells: &HashSet<[i32; 3]>,
    walked: &HashSet<[i32; 3]>,
    cfg: &PlanConfig,
    world: impl Fn([i32; 3]) -> CellKind,
) -> PlanResult {
    let mut hazards = Vec::new();
    let mut seen_haz = HashSet::new();

    let is_goal =
        |p: [i32; 3]| -> bool { if cfg.match_target_y { p == goal } else { p[0] == goal[0] && p[2] == goal[2] } };

    if is_goal(start) {
        return PlanResult { steps: Vec::new(), reaches_goal: true, hazards };
    }

    let y_min = if cfg.match_target_y {
        (start[1].min(goal[1]) - 3).max(cfg.min_y)
    } else if cfg.vertical_detour {
        (start[1].min(cfg.locked_y) - 3).max(cfg.min_y)
    } else {
        start[1].min(cfg.locked_y).max(cfg.min_y)
    };
    let y_max = if cfg.match_target_y {
        (start[1].max(goal[1]) + 3).min(cfg.max_y)
    } else if cfg.vertical_detour {
        (start[1].max(cfg.locked_y) + 2).min(cfg.max_y)
    } else {
        start[1].max(cfg.locked_y).min(cfg.max_y)
    };

    let mut open = BinaryHeap::new();
    let mut g_best: HashMap<([i32; 3], u8), u32> = HashMap::new();
    let mut parent: HashMap<([i32; 3], u8), ([i32; 3], u8)> = HashMap::new();

    let start_key = (start, start_dir.min(3));
    g_best.insert(start_key, 0);
    open.push(HeapNode { f: heuristic(start, goal, cfg), g: 0, pos: start, dir: start_dir.min(3) });

    let mut best_fallback: Option<(([i32; 3], u8), i64, u32)> = None;
    let start_prog = progress_score(start, goal, cfg);
    let mut expansions = 0usize;
    let mut reached_key: Option<([i32; 3], u8)> = None;

    while let Some(cur) = open.pop() {
        let key = (cur.pos, cur.dir);
        if g_best.get(&key).is_some_and(|&best| cur.g > best) {
            continue;
        }
        if is_goal(cur.pos) {
            reached_key = Some(key);
            break;
        }

        if cur.pos != start {
            let prog = progress_score(cur.pos, goal, cfg);
            let better = match best_fallback {
                None => true,
                Some((_, bp, bg)) => prog < bp || (prog == bp && cur.g < bg),
            };
            if better {
                best_fallback = Some((key, prog, cur.g));
            }
        }

        expansions += 1;
        if expansions >= cfg.max_expansions {
            break;
        }

        for (dir_idx, d) in CARDINALS.iter().enumerate() {
            let dir_u8 = dir_idx as u8;
            let nx = cur.pos[0] + d[0];
            let nz = cur.pos[2] + d[2];
            if (nx - start[0]).abs() > cfg.horizon || (nz - start[2]).abs() > cfg.horizon {
                continue;
            }

            // Try flat (dy=0) first, and optionally +1 / -1 if allowed.
            let dys: &[i32] = if cfg.match_target_y || cfg.vertical_detour { &[0, 1, -1] } else { &[0] };

            for &dy in dys {
                let ny = cur.pos[1] + dy;
                if ny < y_min || ny > y_max {
                    continue;
                }
                let next = [nx, ny, nz];
                if doubles_back(walked, next) {
                    continue;
                }

                // Check the destination column + floor + ceiling (a crawl cell: feet under a solid roof).
                let (col_cost, extra_cost) = if cfg.crawl {
                    let Some(mut c) =
                        crawl_step_cost(cur.pos, next, dy, own_cells, cfg, &world, &mut hazards, &mut seen_haz)
                    else {
                        continue;
                    };
                    // A flat cell after a step is entered from the upright position: its head is
                    // dug for the trapdoor to go in, with a roof that holds over it.
                    if dy == 0 && parent.get(&key).is_some_and(|(p, _)| p[1] != cur.pos[1]) {
                        let head = [nx, ny + 1, nz];
                        let Some(hc) =
                            cell_dig_cost(head, own_cells.contains(&head), cfg, &world, &mut hazards, &mut seen_haz)
                        else {
                            continue;
                        };
                        if !roof_ok([nx, ny + 2, nz], cfg, &world, &mut hazards, &mut seen_haz) {
                            continue;
                        }
                        c += hc;
                    }
                    (c, 0)
                } else {
                    let Some(col_cost) = evaluate_column(next, own_cells, cfg, &world, &mut hazards, &mut seen_haz)
                    else {
                        continue;
                    };

                    // Extra headroom checks for vertical transitions.
                    let mut extra_cost = 0u32;
                    if dy == 1 {
                        let headroom = [cur.pos[0], cur.pos[1] + 2, cur.pos[2]];
                        let ceil_above = [cur.pos[0], cur.pos[1] + 3, cur.pos[2]];
                        if cfg.avoid_falling && matches!(world(ceil_above), CellKind::Solid { falling: true, .. }) {
                            continue;
                        }
                        let Some(hc) = cell_dig_cost(
                            headroom,
                            own_cells.contains(&headroom),
                            cfg,
                            &world,
                            &mut hazards,
                            &mut seen_haz,
                        ) else {
                            continue;
                        };
                        extra_cost += hc;
                    } else if dy == -1 {
                        let headroom = [nx, cur.pos[1] + 1, nz];
                        let ceil_above = [nx, cur.pos[1] + 2, nz];
                        if cfg.avoid_falling && matches!(world(ceil_above), CellKind::Solid { falling: true, .. }) {
                            continue;
                        }
                        let Some(hc) = cell_dig_cost(
                            headroom,
                            own_cells.contains(&headroom),
                            cfg,
                            &world,
                            &mut hazards,
                            &mut seen_haz,
                        ) else {
                            continue;
                        };
                        extra_cost += hc;
                    }
                    (col_cost, extra_cost)
                };

                // Turn penalty keeps corridors long and straight instead of zig-zagging.
                let turn_cost = if cur.pos == start {
                    if dir_u8 == cur.dir { 0 } else { 8 }
                } else if dir_u8 == cur.dir {
                    0
                } else if (dir_u8 ^ 1) == cur.dir {
                    45
                } else {
                    18
                };

                // Altitude penalty: strongly prefer staying on locked_y; cheap to return to locked_y.
                let pref_y = if cfg.match_target_y { goal[1] } else { cfg.locked_y };
                let alt_cost = if dy == 0 {
                    (ny - pref_y).unsigned_abs() * 35
                } else {
                    let cur_dev = (cur.pos[1] - pref_y).unsigned_abs();
                    let next_dev = (ny - pref_y).unsigned_abs();
                    if next_dev < cur_dev {
                        28 // returning toward preferred Y
                    } else {
                        130 + next_dev * 40 // leaving preferred Y (only when truly blocked!)
                    }
                };

                let step_cost = col_cost + extra_cost + turn_cost + alt_cost + 5;
                let ng = cur.g.saturating_add(step_cost);
                let nkey = (next, dir_u8);
                if g_best.get(&nkey).is_none_or(|&old| ng < old) {
                    g_best.insert(nkey, ng);
                    parent.insert(nkey, key);
                    let f = ng.saturating_add(heuristic(next, goal, cfg));
                    open.push(HeapNode { f, g: ng, pos: next, dir: dir_u8 });
                }
            }
        }
    }

    let end_key = if let Some(rk) = reached_key {
        Some(rk)
    } else if let Some((fk, prog, _)) = best_fallback
        && prog < start_prog
    {
        Some(fk)
    } else {
        // Even if we had to sidestep around a huge wall temporarily (same or slightly worse score),
        // take the best explored node as long as it moved away from start.
        best_fallback.map(|(fk, _, _)| fk)
    };

    let Some(mut cur) = end_key else {
        return PlanResult { steps: Vec::new(), reaches_goal: false, hazards };
    };

    let mut rev = Vec::new();
    while cur != start_key {
        rev.push(cur.0);
        let Some(&p) = parent.get(&cur) else { break };
        cur = p;
    }
    rev.reverse();

    PlanResult { reaches_goal: reached_key.is_some(), steps: rev, hazards }
}

/// Ordered cells to dig when moving 2x1 from `from` to adjacent `to` (top-to-bottom so head clears first).
pub fn dig_cells_for_step(from: [i32; 3], to: [i32; 3]) -> Vec<[i32; 3]> {
    let dy = to[1] - from[1];
    match dy {
        0 => vec![[to[0], to[1] + 1, to[2]], [to[0], to[1], to[2]]],
        1 => vec![[from[0], from[1] + 2, from[2]], [to[0], to[1] + 1, to[2]], [to[0], to[1], to[2]]],
        -1 => vec![[to[0], from[1] + 1, to[2]], [to[0], from[1], to[2]], [to[0], to[1], to[2]]],
        _ => vec![[to[0], to[1] + 1, to[2]], [to[0], to[1], to[2]]],
    }
}

/// Ordered cells to dig when crawling from `from` to adjacent `to`: just the cell for a level step.
/// A step up digs two more over the old cell (the player stands up and jumps) and the new cell's head;
/// a step down digs two over the new cell, from the old height up. Top first, so the head clears.
pub fn crawl_cells_for_step(from: [i32; 3], to: [i32; 3]) -> Vec<[i32; 3]> {
    match to[1] - from[1] {
        1 => vec![
            [from[0], from[1] + 2, from[2]],
            [to[0], to[1] + 1, to[2]],
            [from[0], from[1] + 1, from[2]],
            [to[0], to[1], to[2]],
        ],
        -1 => vec![[to[0], from[1] + 1, to[2]], [to[0], from[1], to[2]], [to[0], to[1], to[2]]],
        _ => vec![[to[0], to[1], to[2]]],
    }
}

/// The cells a crawl or upright step digs, by the module's size.
pub fn step_cells(crawl: bool, from: [i32; 3], to: [i32; 3]) -> Vec<[i32; 3]> {
    if crawl { crawl_cells_for_step(from, to) } else { dig_cells_for_step(from, to) }
}

// -----------------------------------------------------------------------------
// Angles & Visual Smooth Rotation Helpers
// -----------------------------------------------------------------------------

pub fn wrap_deg(mut deg: f32) -> f32 {
    deg %= 360.0;
    if deg >= 180.0 {
        deg -= 360.0;
    }
    if deg < -180.0 {
        deg += 360.0;
    }
    deg
}

/// Minecraft yaw & pitch from `eye` to 3D `target` point.
pub fn aim_angles(eye: [f64; 3], target: [f64; 3]) -> (f32, f32) {
    let dx = target[0] - eye[0];
    let dy = target[1] - eye[1];
    let dz = target[2] - eye[2];
    let horiz = (dx * dx + dz * dz).sqrt();
    let yaw = (-dx.atan2(dz)).to_degrees() as f32;
    let pitch = (-dy.atan2(horiz)).to_degrees().clamp(-90.0, 90.0) as f32;
    (yaw, pitch)
}

/// Steps `(cur_yaw, cur_pitch)` toward `(tgt_yaw, tgt_pitch)` by at most `max_deg` degrees.
/// Returns `(new_yaw, new_pitch, reached)`.
pub fn step_angles(cur_yaw: f32, cur_pitch: f32, tgt_yaw: f32, tgt_pitch: f32, max_deg: f32) -> (f32, f32, bool) {
    let dy = wrap_deg(tgt_yaw - cur_yaw);
    let dp = tgt_pitch.clamp(-90.0, 90.0) - cur_pitch;
    let dist = (dy * dy + dp * dp).sqrt();
    if dist <= max_deg.max(1.0) || dist <= 1.2 {
        return (cur_yaw + dy, tgt_pitch.clamp(-90.0, 90.0), true);
    }
    let frac = max_deg / dist;
    (cur_yaw + dy * frac, (cur_pitch + dp * frac).clamp(-90.0, 90.0), false)
}

pub fn cardinal_from_yaw(yaw: f32) -> [i32; 3] {
    let rad = f64::from(yaw).to_radians();
    let x = -rad.sin();
    let z = rad.cos();
    if x.abs() >= z.abs() { [if x >= 0.0 { 1 } else { -1 }, 0, 0] } else { [0, 0, if z >= 0.0 { 1 } else { -1 }] }
}

pub fn dir_index_from_vec(d: [i32; 3]) -> u8 {
    match (d[0].signum(), d[2].signum()) {
        (1, 0) => 0,
        (-1, 0) => 1,
        (0, 1) => 2,
        (0, -1) => 3,
        _ => 0,
    }
}

pub fn yaw_for_dir(dx: i32, dz: i32) -> f32 {
    ((-f64::from(dx)).atan2(f64::from(dz))).to_degrees() as f32
}

/// Preferred neighbor face indices (`0..6`, matching `DIRS6`) so axis-oriented blocks (basalt, logs)
/// are placed against a face that reproduces their original `axis` property.
pub fn axis_preferred_faces(axis: Option<&str>) -> [usize; 6] {
    match axis {
        Some("y") => [0, 1, 2, 3, 4, 5],
        Some("z") => [2, 3, 0, 1, 4, 5],
        Some("x") => [4, 5, 0, 1, 2, 3],
        _ => [0, 1, 2, 3, 4, 5],
    }
}

// -----------------------------------------------------------------------------
// Block Classification, Waypoints, Tools & XP Ores
// -----------------------------------------------------------------------------

pub fn resolve_waypoint(book: &waypoints::Book, name: &str, dim: &str) -> Option<[i32; 3]> {
    let q = name.trim();
    if q.is_empty() {
        return None;
    }
    let found = book.points.iter().find(|w| w.name.eq_ignore_ascii_case(q)).or_else(|| {
        let ql = q.to_ascii_lowercase();
        book.points.iter().find(|w| w.name.to_ascii_lowercase().starts_with(&ql))
    })?;
    let p = waypoints::placed(found, dim, true)?;
    Some([p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32])
}

pub fn is_liquid_block(block_id: &str) -> bool {
    let short = block_id.strip_prefix("minecraft:").unwrap_or(block_id);
    matches!(short, "lava" | "water" | "flowing_lava" | "flowing_water" | "bubble_column")
}

pub fn is_unbreakable_block(block_id: &str) -> bool {
    let short = block_id.strip_prefix("minecraft:").unwrap_or(block_id);
    matches!(
        short,
        "bedrock"
            | "barrier"
            | "command_block"
            | "chain_command_block"
            | "repeating_command_block"
            | "structure_block"
            | "jigsaw"
            | "end_portal"
            | "end_portal_frame"
            | "end_gateway"
            | "reinforced_deepslate"
            | "light"
    )
}

pub fn is_falling_block(block_id: &str) -> bool {
    let short = block_id.strip_prefix("minecraft:").unwrap_or(block_id);
    matches!(short, "gravel" | "sand" | "red_sand" | "suspicious_sand" | "suspicious_gravel")
        || short.ends_with("_concrete_powder")
        || short.ends_with("anvil")
}

pub fn is_shovel_block(block_id: &str) -> bool {
    let short = block_id.strip_prefix("minecraft:").unwrap_or(block_id);
    matches!(
        short,
        "soul_sand"
            | "soul_soil"
            | "gravel"
            | "sand"
            | "red_sand"
            | "dirt"
            | "coarse_dirt"
            | "rooted_dirt"
            | "grass_block"
            | "podzol"
            | "mycelium"
            | "clay"
            | "mud"
            | "snow_block"
    )
}

/// Blocks that cannot be restored 1-to-1 in strict stealth if the player lacks Silk Touch
/// (and doesn't already carry a spare copy in inventory).
pub fn needs_silk_for_exact_drop(block_id: &str) -> bool {
    let short = block_id.strip_prefix("minecraft:").unwrap_or(block_id);
    matches!(
        short,
        "stone"
            | "deepslate"
            | "grass_block"
            | "mycelium"
            | "podzol"
            | "crimson_nylium"
            | "warped_nylium"
            | "glowstone"
            | "gilded_blackstone"
            | "gravel"
            | "clay"
            | "ice"
            | "packed_ice"
            | "blue_ice"
            | "sea_lantern"
            | "glass"
            | "bookshelf"
            | "chiseled_bookshelf"
            | "ender_chest"
            | "melon"
            | "sculk"
            | "sculk_catalyst"
            | "sculk_sensor"
            | "calibrated_sculk_sensor"
            | "sculk_shrieker"
            | "sculk_vein"
    ) || short.ends_with("_ore")
        || short.ends_with("_glass")
        || short.ends_with("_glass_pane")
        || short.starts_with("infested_")
}

/// Blocks that can NEVER be restored cleanly even with Silk Touch.
pub fn is_never_restorable(block_id: &str) -> bool {
    let short = block_id.strip_prefix("minecraft:").unwrap_or(block_id);
    matches!(
        short,
        "spawner"
            | "trial_spawner"
            | "vault"
            | "budding_amethyst"
            | "suspicious_sand"
            | "suspicious_gravel"
            | "farmland"
            | "dirt_path"
            | "frosted_ice"
    ) || short.starts_with("infested_")
}

/// Relative A* mining cost for solid blocks so the planner prefers fast/clean blocks.
pub fn block_dig_cost(block_id: &str) -> u32 {
    let short = block_id.strip_prefix("minecraft:").unwrap_or(block_id);
    match short {
        "netherrack" | "crimson_nylium" | "warped_nylium" => 10,
        "soul_sand" | "soul_soil" | "magma_block" => 16,
        "basalt" | "smooth_basalt" | "blackstone" | "stone" | "andesite" | "diorite" | "granite" | "tuff" => 22,
        "nether_quartz_ore" | "nether_gold_ore" | "nether_bricks" => 28,
        "deepslate" | "cobbled_deepslate" => 45,
        "ancient_debris" => 180,
        "obsidian" | "crying_obsidian" | "respawn_anchor" => 260,
        _ => 24,
    }
}

/// Whether the block the world seed predicts goes back instead of the one seen. The seed does
/// not know what players changed, so it wins only where a server may have shown a plain block in
/// place of a hidden ore, and the ore is at hand.
pub fn seed_overrides(seeded: &str, seen: &str, at_hand: bool) -> bool {
    seeded == seen || (at_hand && (seeded.ends_with("_ore") || seeded == "minecraft:ancient_debris"))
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
                | "flowing_water"
                | "flowing_lava"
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

/// Blocks that yield XP orbs when broken with a non-Silk-Touch pickaxe.
/// Strictly excludes iron, gold, and copper ores (no XP drop in vanilla).
pub fn is_xp_ore(block_id: &str) -> bool {
    xp_ore_priority(block_id).is_some()
}

/// Priority score (higher = more XP per block) for carried XP ores used in zero-trace Mending repair.
pub fn xp_ore_priority(block_id: &str) -> Option<u8> {
    let short = block_id.strip_prefix("minecraft:").unwrap_or(block_id);
    match short {
        "emerald_ore" | "deepslate_emerald_ore" => Some(10),
        "diamond_ore" | "deepslate_diamond_ore" => Some(9),
        "nether_quartz_ore" => Some(8),
        "lapis_ore" | "deepslate_lapis_ore" => Some(7),
        "redstone_ore" | "deepslate_redstone_ore" => Some(6),
        "coal_ore" | "deepslate_coal_ore" => Some(4),
        "sculk" => Some(3),
        "nether_gold_ore" => Some(2),
        _ => None,
    }
}

pub fn is_shulker_item(item_id: &str) -> bool {
    let short = item_id.strip_prefix("minecraft:").unwrap_or(item_id);
    short == "shulker_box" || short.ends_with("_shulker_box")
}

/// Mining / Mending drops that should be stashed into a shulker box first to free inventory slots.
pub fn is_stash_drop_priority(item_id: &str) -> bool {
    let short = item_id.strip_prefix("minecraft:").unwrap_or(item_id);
    matches!(
        short,
        "quartz"
            | "coal"
            | "redstone"
            | "lapis_lazuli"
            | "gold_nugget"
            | "flint"
            | "glowstone_dust"
            | "raw_gold"
            | "raw_iron"
            | "raw_copper"
            | "diamond"
            | "emerald"
    )
}

/// Items that Stealth Tunnel must NEVER stash into a shulker box.
pub fn is_protected_from_stash(item_id: &str, queued_blocks: &[String]) -> bool {
    let short = item_id.strip_prefix("minecraft:").unwrap_or(item_id);
    if is_shulker_item(short)
        || is_xp_ore(short)
        || short.ends_with("_pickaxe")
        || short.ends_with("_shovel")
        || short.ends_with("_sword")
        || short.ends_with("_axe")
        || short.ends_with("_helmet")
        || short.ends_with("_chestplate")
        || short.ends_with("_leggings")
        || short.ends_with("_boots")
        || matches!(
            short,
            "experience_bottle"
                | "totem_of_undying"
                | "elytra"
                | "firework_rocket"
                | "ender_pearl"
                | "flint_and_steel"
                | "obsidian"
                | "golden_apple"
                | "enchanted_golden_apple"
                | "golden_carrot"
                | "cooked_beef"
                | "cooked_porkchop"
                | "bread"
                | "shield"
        )
    {
        return true;
    }
    let norm = normalize_drop_to_block(item_id);
    queued_blocks.iter().any(|q| normalize_drop_to_block(q) == norm)
}

/// Primary item dropped when breaking an XP ore without Silk Touch (used to verify inventory room).
pub fn xp_ore_drop_item(block_id: &str) -> Option<&'static str> {
    let short = block_id.strip_prefix("minecraft:").unwrap_or(block_id);
    match short {
        "emerald_ore" | "deepslate_emerald_ore" => Some("minecraft:emerald"),
        "diamond_ore" | "deepslate_diamond_ore" => Some("minecraft:diamond"),
        "nether_quartz_ore" => Some("minecraft:quartz"),
        "lapis_ore" | "deepslate_lapis_ore" => Some("minecraft:lapis_lazuli"),
        "redstone_ore" | "deepslate_redstone_ore" => Some("minecraft:redstone"),
        "coal_ore" | "deepslate_coal_ore" => Some("minecraft:coal"),
        "nether_gold_ore" => Some("minecraft:gold_nugget"),
        "sculk" => None, // sculk drops XP only, no item!
        _ => None,
    }
}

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

/// Loose aliases ONLY used when `strict_stealth` is OFF.
pub fn loose_matching_items_for(block_id: &str) -> Vec<&'static str> {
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
            .max_by_key(|t| (t.silk_touch == prefer_silk, t.efficiency, t.durability > min_durability, t.durability))
    };

    if auto_repair {
        if was_repairing && let Some(m) = tools.iter().find(|t| t.mending && t.durability < repair_to) {
            return ToolAction::ContinueRepair { damaged_slot: m.slot };
        }
        let primary = best_dig(false);
        if let Some(p) = primary
            && p.mending
            && p.durability <= repair_below.max(min_durability)
        {
            return ToolAction::StartRepair { damaged_slot: p.slot };
        }
    }

    if let Some(p) = best_dig(true) { ToolAction::UseTool { slot: p.slot } } else { ToolAction::StopLowDurability }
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
    pub keep_y: bool,
    pub search: Field,
    scroll: Scroll,
    hits: Vec<(Rect, Hit)>,
    shown: Vec<usize>,
}

impl WaypointPicker {
    pub fn new(entries: Vec<WaypointOption>, current: String, keep_y: bool) -> Self {
        Self {
            entries,
            current,
            keep_y,
            search: Field::focused(),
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
        let w = 540.0f32.min(screen[0] - 40.0).max(300.0);
        let h = 420.0f32.min(screen[1] - 40.0).max(240.0);
        let x = ((screen[0] - w) * 0.5).round();
        let y = ((screen[1] - h) * 0.5).round();
        ui.rect([0.0, 0.0, screen[0], screen[1]], 0.0, 0x91000000);
        ui.rect([x, y, w, h], 12.0, BG);
        ui.rect([x, y, w, 48.0], 12.0, S2);

        ui.text([x + 20.0, y + 14.0], "Stealth Tunnel — Choose Waypoint", bold(16), INK);
        let subtitle = if self.keep_y {
            "Nether <-> Overworld 1:8 scaled (Altitude = Keep current Y: waypoint Y is ignored)"
        } else {
            "Select a waypoint (Nether <-> Overworld 1:8 coordinates shown)"
        };
        ui.text([x + 20.0, y + 34.0], subtitle, medium(11), DIM);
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
            ui.line(area, "No waypoints found. Add one with .wp add <name>", medium(13), DIM, Align::Middle);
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
                ui.text([r[0] + 10.0, r[1] + 5.0], &entry.name, bold(13), if selected { BG } else { INK });
                let coords = if self.keep_y {
                    format!(
                        "{} -> X {} Z {}  ({:.0} blocks)",
                        entry.dim_label, entry.scaled_pos[0], entry.scaled_pos[2], entry.dist_m
                    )
                } else {
                    format!(
                        "{} -> {} {} {}  ({:.0} blocks)",
                        entry.dim_label, entry.scaled_pos[0], entry.scaled_pos[1], entry.scaled_pos[2], entry.dist_m
                    )
                };
                ui.text([r[0] + 10.0, r[1] + 22.0], &coords, medium(11), if selected { BG } else { SOFT });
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
                self.search.deselect();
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

    fn solid() -> CellKind {
        CellKind::Solid { dig_cost: 10, falling: false, unrestorable: false }
    }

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
    }

    #[test]
    fn planner_holds_locked_y_and_ignores_lower_waypoint_y() {
        let own = HashSet::new();
        let cfg = PlanConfig { locked_y: 120, match_target_y: false, ..PlanConfig::default() };
        let res = plan_corridor([0, 120, 0], 0, [10, 64, 0], &own, &HashSet::new(), &cfg, |_| solid());
        assert!(res.reaches_goal);
        assert_eq!(res.steps.len(), 10);
        assert!(res.steps.iter().all(|p| p[1] == 120));
        assert_eq!(res.steps.last(), Some(&[10, 120, 0]));
    }

    #[test]
    fn a_tunnel_ending_on_a_new_stretch_still_owes_the_column_beside() {
        let mut q = BackfillQueue::default();
        for (x, y) in [(9, 80), (9, 81), (10, 80), (10, 81)] {
            q.record([x, y, 0], "minecraft:netherrack".into(), None, 0, false, 0);
        }
        assert!(q.behind(0).is_empty());
        let left: Vec<[i32; 3]> = q.left_open(0, [10, 80, 0]).iter().map(|e| e.pos).collect();
        assert_eq!(left, [[9, 80, 0], [9, 81, 0]]);
    }

    #[test]
    fn planner_never_leads_back_along_the_way() {
        // A corridor that ends at x = 0 with the goal beyond: only the way already walked is left.
        let world = |p: [i32; 3]| if p[0] > 0 || p[2] != 0 { CellKind::Unbreakable } else { solid() };
        let own = HashSet::new();
        let cfg = PlanConfig { locked_y: 120, vertical_detour: false, ..PlanConfig::default() };
        let back = plan_corridor([0, 120, 0], 0, [8, 120, 0], &own, &HashSet::new(), &cfg, world);
        assert_eq!(back.steps.first(), Some(&[-1, 120, 0]));
        let mut state = State::default();
        state.new_segment([-2, 120, 0]);
        state.trail.extend([[-1, 120, 0], [0, 120, 0]]);
        let res = plan_corridor([0, 120, 0], 0, [8, 120, 0], &own, &state.walked(), &cfg, world);
        assert!(res.steps.is_empty(), "{:?}", res.steps);
    }

    #[test]
    fn a_column_walked_through_is_not_entered_again_one_block_lower_or_higher() {
        let walked = HashSet::from([[0, 90, 0]]);
        // Head and feet shared, the floor dug out, the old floor as a ceiling to stand under.
        assert!([88, 89, 90, 91].iter().all(|&y| doubles_back(&walked, [0, y, 0])));
        assert!(!doubles_back(&walked, [0, 87, 0]));
        assert!(!doubles_back(&walked, [0, 92, 0]));
        assert!(!doubles_back(&walked, [1, 90, 0]));
    }

    #[test]
    fn the_way_before_stays_closed_until_the_target_changes() {
        let mut state = State::default();
        state.new_segment([0, 120, 0]);
        state.trail.push([1, 120, 0]);
        state.new_segment([1, 120, 0]);
        assert!(state.walked().contains(&[0, 120, 0]));
        state.retarget();
        assert!(!state.walked().contains(&[0, 120, 0]));
        state.trail.push([2, 120, 0]);
        state.new_segment([2, 120, 0]);
        assert_eq!(state.walked(), HashSet::from([[2, 120, 0]]));
    }

    #[test]
    fn planner_routes_around_lava_with_one_block_buffer() {
        let own = HashSet::new();
        let cfg = PlanConfig { locked_y: 120, ..PlanConfig::default() };
        let lava = [5, 120, 0];
        let res = plan_corridor([0, 120, 0], 0, [10, 120, 0], &own, &HashSet::new(), &cfg, |p| {
            if p == lava { CellKind::Liquid } else { solid() }
        });
        assert!(res.reaches_goal);
        assert!(res.steps.iter().all(|p| p[1] == 120), "should route horizontally around lava");
        // No stepped feet or head cell may equal lava OR be orthogonally adjacent to lava!
        for &s in &res.steps {
            for cell in [s, [s[0], s[1] + 1, s[2]]] {
                let manhattan = (cell[0] - lava[0]).abs() + (cell[1] - lava[1]).abs() + (cell[2] - lava[2]).abs();
                assert!(manhattan >= 2, "cell {cell:?} violated 1-block lava safety buffer around {lava:?}");
            }
        }
        assert!(res.hazards.iter().any(|h| h.kind == HazardKind::Liquid && h.pos == lava));
    }

    #[test]
    fn planner_routes_around_hanging_bedrock_and_dips_only_if_walled() {
        let own = HashSet::new();
        let cfg = PlanConfig { locked_y: 122, vertical_detour: true, ..PlanConfig::default() };
        // Single bedrock block at head height (Y=123) -> should sidestep horizontally on Y=122.
        let res_side = plan_corridor([0, 122, 0], 0, [8, 122, 0], &own, &HashSet::new(), &cfg, |p| {
            if p == [4, 123, 0] { CellKind::Unbreakable } else { solid() }
        });
        assert!(res_side.reaches_goal);
        assert!(res_side.steps.iter().all(|p| p[1] == 122));

        // Full bedrock wall across all Z at x=4, y=123 -> must dip to y=121 and return to y=122!
        let res_dip = plan_corridor([0, 122, 0], 0, [8, 122, 0], &own, &HashSet::new(), &cfg, |p| {
            if p[0] == 4 && p[1] >= 123 { CellKind::Unbreakable } else { solid() }
        });
        assert!(res_dip.reaches_goal);
        assert!(res_dip.steps.iter().any(|p| p[1] == 121));
        assert_eq!(res_dip.steps.last(), Some(&[8, 122, 0]));
    }

    #[test]
    fn planner_avoids_falling_gravel_ceiling_and_open_caves() {
        let own = HashSet::new();
        let cfg = PlanConfig { locked_y: 120, ..PlanConfig::default() };
        let res = plan_corridor([0, 120, 0], 0, [8, 120, 0], &own, &HashSet::new(), &cfg, |p| {
            if p == [3, 122, 0] {
                CellKind::Solid { dig_cost: 15, falling: true, unrestorable: false }
            } else if p == [5, 120, 0] || p == [5, 121, 0] {
                CellKind::Air
            } else {
                solid()
            }
        });
        assert!(res.reaches_goal);
        assert!(!res.steps.contains(&[3, 120, 0]), "must avoid gravel directly above head");
        assert!(!res.steps.contains(&[5, 120, 0]), "must avoid open air cave");
    }

    #[test]
    fn planner_avoids_zigzag_with_turn_penalty() {
        let own = HashSet::new();
        let cfg = PlanConfig { locked_y: 120, ..PlanConfig::default() };
        let res = plan_corridor([0, 120, 0], 0, [8, 120, 8], &own, &HashSet::new(), &cfg, |_| solid());
        assert!(res.reaches_goal);
        // Count direction changes: should be just 1 clean 90° turn, not a 15-turn staircase!
        let mut turns = 0usize;
        let mut prev = [0, 120, 0];
        let mut prev_d: Option<[i32; 3]> = None;
        for &s in &res.steps {
            let d = [s[0] - prev[0], 0, s[2] - prev[2]];
            if let Some(pd) = prev_d
                && pd != d
            {
                turns += 1;
            }
            prev_d = Some(d);
            prev = s;
        }
        assert!(turns <= 1, "expected at most 1 clean turn, got {turns}");
    }

    #[test]
    fn backfill_goes_farthest_back_first_and_only_behind_the_player() {
        let mut q = BackfillQueue::new(32);
        for (x, step) in [(1, 1), (2, 2), (3, 3)] {
            q.record([x, 121, 0], "minecraft:netherrack".into(), None, 1, false, step);
            q.record([x, 120, 0], "minecraft:netherrack".into(), None, 1, false, step);
        }
        // Standing in x=3 (index 3): x=1 and x=2 are behind, x=3 is the own cell.
        let eye = [3.5, 121.62, 0.5];
        let history = [[3.5, 120.0, 0.5]];
        let elig: Vec<[i32; 3]> = q.eligible(3, &history, eye).iter().map(|e| e.pos).collect();
        assert_eq!(elig, [[1, 120, 0], [1, 121, 0], [2, 120, 0], [2, 121, 0]]);
        assert!(q.farthest_behind(3, eye) > 2.0);
        assert_eq!(q.first_step(), Some(1));
        // Just left x=2: its cells still touch where the player was.
        let moving = [[2.8, 120.0, 0.5], [3.2, 120.0, 0.5]];
        assert_eq!(q.eligible(3, &moving, eye).len(), 2);

        // Sending does not remove the entry; the timeout puts it back and counts.
        q.mark_sent([1, 120, 0], 10);
        assert!(q.contains([1, 120, 0]));
        q.reset_stale_pending(10 + CONFIRM_TIMEOUT_TICKS, CONFIRM_TIMEOUT_TICKS);
        assert_eq!(q.entries.iter().find(|e| e.pos == [1, 120, 0]).map(|e| e.attempts), Some(1));
        assert!(q.mark_confirmed([1, 120, 0]));
        assert!(!q.contains([1, 120, 0]));

        // Walked through again later on: open until then.
        q.keep_open([1, 121, 0], 9);
        assert!(q.behind(3).iter().all(|e| e.pos != [1, 121, 0]));
        q.restart();
        assert_eq!(q.first_step(), Some(0));
    }

    #[test]
    fn a_mob_in_the_cell_is_waited_for_then_named() {
        let mut q = BackfillQueue::new(32);
        q.record([256, 80, 250], "minecraft:netherrack".into(), None, 1, false, 1);
        // Two piglins (0.6 x 1.95) stand in the cell: held back, never sent, no attempt counted.
        assert!(mob_in_cell([256.5, 80.0, 250.5], 0.6, 1.95, [256, 80, 250]));
        for _ in 0..MOB_WAIT_TICKS {
            q.wait_for_mob([256, 80, 250]);
        }
        assert_eq!(q.refused(|_| true), None);
        assert_eq!(q.entries[0].attempts, 0);
        // The wait is over: the pause says a mob is in the way.
        q.wait_for_mob([256, 80, 250]);
        let r = q.refused(|_| false).expect("waited out");
        assert!(r.by_mob);
        assert!(r.text().contains("mob stands in the way of sealing 256 80 250"), "{}", r.text());
    }

    #[test]
    fn a_mob_that_leaves_gives_the_next_one_a_fresh_wait() {
        let mut q = BackfillQueue::new(32);
        q.record([1, 80, 1], "minecraft:netherrack".into(), None, 1, false, 1);
        for _ in 0..MOB_WAIT_TICKS {
            q.wait_for_mob([1, 80, 1]);
        }
        q.mob_left([1, 80, 1]);
        assert_eq!(q.entries[0].mob_wait, 0);
        q.wait_for_mob([1, 80, 1]);
        assert_eq!(q.refused(|_| true), None);
    }

    #[test]
    fn a_refusal_without_a_mob_says_the_server_refused() {
        let mut q = BackfillQueue::new(32);
        q.record([5, 80, 5], "minecraft:netherrack".into(), None, 1, false, 1);
        for _ in 0..MAX_BACKFILL_ATTEMPTS {
            q.mark_sent([5, 80, 5], 0);
            q.reset_stale_pending(CONFIRM_TIMEOUT_TICKS, CONFIRM_TIMEOUT_TICKS);
        }
        let plain = q.refused(|_| false).expect("too many attempts");
        assert!(!plain.by_mob);
        assert_eq!(plain.text(), "Stealth Tunnel paused: server refused backfill at 5 80 5 after retries");
        // The same refusal with a mob beside the cell is put down to the mob.
        assert!(q.refused(|p| p == [5, 80, 5]).is_some_and(|r| r.by_mob));
    }

    #[test]
    fn a_pocket_is_dug_beside_the_start_never_ahead() {
        let c = pocket_candidates([10, 80, 10], [1, 0, 0]);
        assert_eq!(c.len(), 6);
        assert!(!c.contains(&[11, 80, 10]) && !c.contains(&[11, 81, 10]));
        // Feet height first, the sides before the cell behind.
        assert_eq!(c[..3], [[10, 80, 11], [10, 80, 9], [9, 80, 10]]);
        assert!(c[3..].iter().all(|p| p[1] == 81));
        let s = pocket_candidates([0, 80, 0], [0, 0, -1]);
        assert!(!s.contains(&[0, 80, -1]));
        assert!(s.contains(&[0, 80, 1]));
    }

    #[test]
    fn a_mob_box_covers_the_cells_it_stands_in_only() {
        // A mob straddling x=10/11 is in both cells, not in the one beside them.
        assert!(mob_in_cell([11.0, 64.0, 5.5], 0.6, 1.95, [10, 64, 5]));
        assert!(mob_in_cell([11.0, 64.0, 5.5], 0.6, 1.95, [11, 65, 5]));
        assert!(!mob_in_cell([11.0, 64.0, 5.5], 0.6, 1.95, [12, 64, 5]));
        assert!(!mob_in_cell([11.0, 64.0, 5.5], 0.6, 1.95, [10, 67, 5]));
        assert!(!mob_in_cell([11.0, 64.0, 5.5], 0.6, 1.95, [10, 62, 5]));
    }

    #[test]
    fn the_seed_does_not_outvote_what_was_there() {
        assert!(seed_overrides("minecraft:netherrack", "minecraft:netherrack", false));
        assert!(!seed_overrides("minecraft:deepslate", "minecraft:netherrack", true));
        assert!(seed_overrides("minecraft:ancient_debris", "minecraft:netherrack", true));
        assert!(!seed_overrides("minecraft:iron_ore", "minecraft:stone", false));
    }

    #[test]
    fn a_full_queue_refuses_instead_of_dropping() {
        let mut q = BackfillQueue::new(10);
        for x in 0..10 {
            assert!(q.record([x, 70, 0], "minecraft:netherrack".into(), None, 1, false, 1));
        }
        assert!(q.is_full());
        assert!(!q.record([99, 70, 0], "minecraft:netherrack".into(), None, 1, false, 1));
        assert!(q.contains([0, 70, 0]));
    }

    #[test]
    fn smooth_angle_step_handles_wraparound() {
        let (y1, p1, done1) = step_angles(170.0, 0.0, -170.0, 0.0, 10.0);
        assert!(!done1);
        assert!((wrap_deg(y1 - 180.0)).abs() < 0.01);
        assert!((p1 - 0.0).abs() < 0.01);

        let (y2, _, done2) = step_angles(y1, p1, -170.0, 0.0, 15.0);
        assert!(done2);
        assert!((wrap_deg(y2 - (-170.0))).abs() < 0.01);
    }

    #[test]
    fn shulker_protection_and_priority_drops() {
        assert!(is_shulker_item("minecraft:shulker_box"));
        assert!(is_shulker_item("minecraft:purple_shulker_box"));
        assert!(!is_shulker_item("minecraft:netherrack"));

        assert!(is_stash_drop_priority("minecraft:quartz"));
        assert!(is_stash_drop_priority("minecraft:flint"));
        assert!(!is_stash_drop_priority("minecraft:netherrack"));

        let queued = vec!["minecraft:basalt".to_owned()];
        assert!(is_protected_from_stash("minecraft:basalt", &queued));
        assert!(is_protected_from_stash("minecraft:netherite_pickaxe", &queued));
        assert!(is_protected_from_stash("minecraft:purple_shulker_box", &queued));
        assert!(is_protected_from_stash("minecraft:nether_quartz_ore", &queued));
        assert!(is_protected_from_stash("minecraft:experience_bottle", &queued));
        assert!(!is_protected_from_stash("minecraft:quartz", &queued));
        assert!(!is_protected_from_stash("minecraft:netherrack", &queued));
    }

    #[test]
    fn xp_ore_priorities_and_drops() {
        assert!(
            xp_ore_priority("minecraft:nether_quartz_ore").unwrap() > xp_ore_priority("minecraft:coal_ore").unwrap()
        );
        assert_eq!(xp_ore_drop_item("minecraft:nether_quartz_ore"), Some("minecraft:quartz"));
        assert_eq!(xp_ore_drop_item("minecraft:sculk"), None);
        assert!(!is_xp_ore("minecraft:iron_ore"));
        assert!(!is_xp_ore("minecraft:ancient_debris"));
    }

    #[test]
    fn tool_evaluation_enforces_durability_guard_and_repair_hysteresis() {
        let tools = vec![
            PickCandidate {
                slot: 0,
                durability: 30,
                max_durability: 1561,
                silk_touch: true,
                mending: true,
                efficiency: 5,
            },
            PickCandidate {
                slot: 1,
                durability: 800,
                max_durability: 1561,
                silk_touch: false,
                mending: true,
                efficiency: 5,
            },
        ];
        assert_eq!(evaluate_tools(&tools, true, 15, true, 40, 250, false), ToolAction::StartRepair { damaged_slot: 0 });
        let healing = vec![
            PickCandidate {
                slot: 0,
                durability: 150,
                max_durability: 1561,
                silk_touch: true,
                mending: true,
                efficiency: 5,
            },
            PickCandidate {
                slot: 1,
                durability: 800,
                max_durability: 1561,
                silk_touch: false,
                mending: true,
                efficiency: 5,
            },
        ];
        assert_eq!(
            evaluate_tools(&healing, true, 15, true, 40, 250, true),
            ToolAction::ContinueRepair { damaged_slot: 0 }
        );
        let healed = vec![
            PickCandidate {
                slot: 0,
                durability: 250,
                max_durability: 1561,
                silk_touch: true,
                mending: true,
                efficiency: 5,
            },
            PickCandidate {
                slot: 1,
                durability: 800,
                max_durability: 1561,
                silk_touch: false,
                mending: true,
                efficiency: 5,
            },
        ];
        assert_eq!(evaluate_tools(&healed, true, 15, true, 40, 250, true), ToolAction::UseTool { slot: 0 });
    }

    fn crawl_world(stone: impl Fn([i32; 3]) -> bool) -> impl Fn([i32; 3]) -> CellKind {
        move |p| {
            if stone(p) { CellKind::Solid { dig_cost: 10, falling: false, unrestorable: false } } else { CellKind::Air }
        }
    }

    fn crawl_cfg() -> PlanConfig {
        PlanConfig { crawl: true, locked_y: 120, vertical_detour: false, ..PlanConfig::default() }
    }

    #[test]
    fn crawl_plans_a_straight_corridor_of_single_cells() {
        let world = crawl_world(|_| true);
        let plan = plan_corridor(
            [0, 120, 0],
            0,
            [10, 120, 0],
            &HashSet::from([[0, 120, 0]]),
            &HashSet::new(),
            &crawl_cfg(),
            &world,
        );
        assert!(plan.reaches_goal);
        assert_eq!(plan.steps.len(), 10);
        assert!(plan.steps.iter().all(|p| p[1] == 120));
    }

    #[test]
    fn crawl_needs_a_solid_roof_that_stays_up() {
        // Open air one above the corridor's line: it cannot be crawled (no roof to hold the pose).
        let world = crawl_world(|p| !(p[1] == 121 && p[0] >= 3));
        let plan = plan_corridor(
            [0, 120, 0],
            0,
            [10, 120, 0],
            &HashSet::from([[0, 120, 0]]),
            &HashSet::new(),
            &crawl_cfg(),
            &world,
        );
        assert!(plan.steps.iter().all(|p| p[0] < 3 || p[2] != 0), "{:?}", plan.steps);
        // Gravel as the roof would fall in as soon as the cell under it is dug.
        let gravel = |p: [i32; 3]| {
            if p[1] == 121 && p[0] >= 3 {
                CellKind::Solid { dig_cost: 10, falling: true, unrestorable: false }
            } else {
                CellKind::Solid { dig_cost: 10, falling: false, unrestorable: false }
            }
        };
        let plan = plan_corridor(
            [0, 120, 0],
            0,
            [10, 120, 0],
            &HashSet::from([[0, 120, 0]]),
            &HashSet::new(),
            &crawl_cfg(),
            gravel,
        );
        assert!(plan.hazards.iter().any(|h| h.kind == HazardKind::Falling));
        assert!(plan.steps.iter().all(|p| p[0] < 3 || p[2] != 0));
        // Lava beside the feet cell is kept a block away like in the upright mode.
        let lava = |p: [i32; 3]| {
            if p == [5, 120, 1] {
                CellKind::Liquid
            } else {
                CellKind::Solid { dig_cost: 10, falling: false, unrestorable: false }
            }
        };
        let plan = plan_corridor(
            [0, 120, 0],
            0,
            [10, 120, 0],
            &HashSet::from([[0, 120, 0]]),
            &HashSet::new(),
            &crawl_cfg(),
            lava,
        );
        assert!(
            plan.steps.iter().all(|p| (p[0] - 5).abs() + (p[1] - 120).abs() + (p[2] - 1).abs() > 1),
            "{:?}",
            plan.steps
        );
    }

    #[test]
    fn crawl_bedrock_roof_is_the_goal_not_a_hazard() {
        let world = |p: [i32; 3]| {
            if p[1] >= 121 {
                CellKind::Unbreakable
            } else {
                CellKind::Solid { dig_cost: 5, falling: false, unrestorable: false }
            }
        };
        let plan = plan_corridor(
            [0, 120, 0],
            0,
            [8, 120, 0],
            &HashSet::from([[0, 120, 0]]),
            &HashSet::new(),
            &crawl_cfg(),
            world,
        );
        assert!(plan.reaches_goal);
    }

    #[test]
    fn crawl_steps_dig_what_the_walker_needs() {
        let a = [0, 80, 0];
        assert_eq!(crawl_cells_for_step(a, [1, 80, 0]), vec![[1, 80, 0]]);
        // Down: two over the new cell (the way back is a jump), then the cell.
        assert_eq!(crawl_cells_for_step(a, [1, 79, 0]), vec![[1, 81, 0], [1, 80, 0], [1, 79, 0]]);
        // Up: two over the old cell for the jump, the new cell and its head.
        let up = crawl_cells_for_step(a, [1, 81, 0]);
        assert_eq!(up.len(), 4);
        for c in [[0, 81, 0], [0, 82, 0], [1, 81, 0], [1, 82, 0]] {
            assert!(up.contains(&c), "{c:?} in {up:?}");
        }
        assert_eq!(step_cells(false, a, [1, 80, 0]).len(), 2);
        assert_eq!(step_cells(true, a, [1, 80, 0]).len(), 1);
    }

    #[test]
    fn crawl_detours_by_a_step_when_the_level_is_walled() {
        // Bedrock across the level's way at y=120 from x=3: the way goes up a block and on.
        let world = |p: [i32; 3]| {
            if p[0] == 3 && p[1] == 120 {
                CellKind::Unbreakable
            } else if p[1] == 0 {
                CellKind::Air
            } else {
                CellKind::Solid { dig_cost: 10, falling: false, unrestorable: false }
            }
        };
        let cfg = PlanConfig { vertical_detour: true, ..crawl_cfg() };
        let plan =
            plan_corridor([0, 120, 0], 0, [8, 120, 0], &HashSet::from([[0, 120, 0]]), &HashSet::new(), &cfg, world);
        assert!(plan.reaches_goal, "{:?}", plan.steps);
        assert!(plan.steps.iter().any(|p| p[1] != 120) || plan.steps.iter().any(|p| p[2] != 0));
    }

    #[test]
    fn crawl_flat_cell_after_a_step_needs_a_head_to_dig() {
        // A wall of bedrock from y=120 up across x=4: a step down at x=3 would land the walker
        // upright before it, with no head to dig for the trapdoor. Nothing goes there.
        let world = |p: [i32; 3]| {
            if p[0] == 4 && p[1] >= 120 && p[2].abs() <= 60 {
                CellKind::Unbreakable
            } else if p[1] == 0 {
                CellKind::Air
            } else {
                CellKind::Solid { dig_cost: 10, falling: false, unrestorable: false }
            }
        };
        let cfg = PlanConfig { vertical_detour: true, ..crawl_cfg() };
        let plan =
            plan_corridor([0, 120, 0], 0, [8, 120, 0], &HashSet::from([[0, 120, 0]]), &HashSet::new(), &cfg, world);
        assert!(!plan.steps.contains(&[4, 119, 0]), "{:?}", plan.steps);
    }

    #[test]
    fn gate_trapdoor_goes_against_the_wall_ahead_not_the_way_back() {
        let from = [0, 80, 0];
        let cell = [1, 80, 0];
        // Everything around the cell's head is rock except the cell the player comes from.
        let solid = |p: [i32; 3]| p != [0, 81, 0];
        assert_eq!(gate_wall(from, cell, solid), Some(5));
        // Rock ahead is open: the side wall is used.
        let solid = |p: [i32; 3]| p != [0, 81, 0] && p != [2, 81, 0];
        let i = gate_wall(from, cell, solid).unwrap();
        assert!(i == 2 || i == 3, "{i}");
        // Nothing to set it against.
        assert_eq!(gate_wall(from, cell, |_| false), None);
    }

    #[test]
    fn only_a_wooden_trapdoor_is_one_to_crawl_by() {
        assert!(is_crawl_trapdoor("minecraft:oak_trapdoor"));
        assert!(is_crawl_trapdoor("minecraft:crimson_trapdoor"));
        assert!(!is_crawl_trapdoor("minecraft:iron_trapdoor"));
        assert!(!is_crawl_trapdoor("minecraft:oak_door"));
    }

    #[test]
    fn a_crawling_body_does_not_reach_the_cell_above_its_feet() {
        let history = [[0.5, 80.0, 0.5]];
        assert!(overlaps_any_body(&history, [0, 80, 0], true));
        assert!(!overlaps_any_body(&history, [0, 81, 0], true));
        assert!(overlaps_any_body(&history, [0, 81, 0], false));
    }

    fn inv(items: &[(usize, &'static str)]) -> Vec<Option<&'static str>> {
        let mut v = vec![None; 36];
        for &(i, name) in items {
            v[i] = Some(name);
        }
        v
    }

    #[test]
    fn empty_off_hand_gets_back_to_an_empty_slot_not_a_block() {
        // The off hand was empty; the origin slot (3) was taken by the block to seal with meanwhile.
        let slots = inv(&[(3, "minecraft:netherrack"), (0, "minecraft:diamond_pickaxe")]);
        assert_eq!(offhand_return_slot(Some(3), None, &slots), Some(1));
        // The origin is still free: it is the one.
        let slots = inv(&[(0, "minecraft:diamond_pickaxe")]);
        assert_eq!(offhand_return_slot(Some(3), None, &slots), Some(3));
    }

    #[test]
    fn off_hand_item_comes_back_from_wherever_it_went() {
        // Netherrack was in the off hand; it stands in the origin slot.
        let slots = inv(&[(3, "minecraft:netherrack")]);
        assert_eq!(offhand_return_slot(Some(3), Some("minecraft:netherrack"), &slots), Some(3));
        // It moved to another slot while the pickaxe was in the off hand.
        let slots = inv(&[(3, "minecraft:cobblestone"), (12, "minecraft:netherrack")]);
        assert_eq!(offhand_return_slot(Some(3), Some("minecraft:netherrack"), &slots), Some(12));
        // It was used up: the pickaxe goes to a free slot rather than swapping in something else.
        let slots = inv(&[(3, "minecraft:cobblestone")]);
        assert_eq!(offhand_return_slot(Some(3), Some("minecraft:netherrack"), &slots), Some(0));
    }

    #[test]
    fn full_inventory_keeps_the_pickaxe_in_the_off_hand() {
        let mut slots = vec![Some("minecraft:stone"); 36];
        assert_eq!(offhand_return_slot(Some(3), None, &slots), None);
        slots[20] = None;
        assert_eq!(offhand_return_slot(Some(3), None, &slots), Some(20));
    }
}
