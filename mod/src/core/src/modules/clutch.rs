//! Clutch: a long fall ends in water poured from a hotbar bucket just before the ground, then
//! taken back. Only the packet looks down.

use crate::{module::{Category, Info}, setting::Setting};

pub const ID: &str = "clutch";

pub fn info() -> Info {
    Info::new(ID, "Clutch", Category::Movement, "Pours water under a long fall.")
        .setting(Setting::float("min_fall", "Minimum fall", 4.0, 3.0, 64.0, 0.5).unit(" blocks"))
        .setting(Setting::bool("pick_up", "Pick up", true).help("The water goes back into the bucket after landing."))
}

/// The bucket's reach (4.5 from the eyes, 1.62 up) from where the server last saw the player: one
/// tick's fall above where the client is now. The ground must also not be reached this very tick.
pub fn pour_now(ground_below: f64, falling_speed: f64) -> bool {
    ground_below > 0.05 && ground_below + falling_speed <= 2.7
}

/// A fall faster than a tick's step of one block gives the bucket's reach too narrow a window (it
/// is `2.7 - speed` wide and the fall skips `speed` a tick): near the ground it is held to one block a tick.
pub fn slow_to_reach(ground_below: f64, velocity_y: f64) -> Option<f64> {
    (ground_below <= 7.0 && velocity_y < -1.0).then_some(-1.0)
}

/// The fall through the poured water, held so the server sees the player in it before the ground: it resets
/// a fall only in its own tick with the player in water, so a fall that crosses the one-block water in a single
/// move lands with all its distance. Above the water, the next move stops `IN_WATER_AT` over the floor (inside
/// the water); in it, the fall is held to `IN_WATER_SPEED` a tick, a few ticks to the floor.
pub const IN_WATER_AT: f64 = 0.5;
pub const IN_WATER_SPEED: f64 = 0.2;
pub fn ease_into_water(feet: f64, velocity_y: f64, floor: f64, in_water: bool) -> Option<f64> {
    if in_water {
        return (velocity_y < -IN_WATER_SPEED).then_some(-IN_WATER_SPEED);
    }
    let stop = floor + IN_WATER_AT;
    (feet > stop && feet + velocity_y < stop).then_some(stop - feet)
}

/// Blocks that can hold water in their own cell: a bucket poured on one fills it ("waterlogs" it)
/// instead of putting water above it.
pub fn waterloggable(id: &str) -> bool {
    let id = id.strip_prefix("minecraft:").unwrap_or(id);
    const ENDS: &[&str] = &["_stairs", "_slab", "_trapdoor", "_fence", "_wall", "_pane", "_sign", "_candle", "_campfire", "_coral_fan", "_coral"];
    const IS: &[&str] = &["chain", "lantern", "soul_lantern", "iron_bars", "ladder", "scaffolding", "campfire", "soul_campfire", "sea_pickle", "conduit", "heavy_core", "lightning_rod", "copper_chain"];
    ENDS.iter().any(|e| id.ends_with(e)) || IS.contains(&id) || id.ends_with("_chain") || id.ends_with("_lantern") || id.ends_with("_bars") || id.ends_with("_lightning_rod")
}

/// The block a fall will end on: the cell of its top, how high that top is, and whether water poured on
/// it goes into it (`waterlogs`) and the two cells above are free (`clear`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    pub cell: [i32; 3],
    pub top: f64,
    pub waterlogs: bool,
    pub clear: bool,
}

impl Column {
    /// Whether a fall onto it ends in water: water that fills the block itself reaches 8/9 of the cell, so
    /// a top higher than that (a stair's upper step, a top slab) stands above it.
    pub fn saves(&self) -> bool {
        self.clear && (!self.waterlogs || self.top - f64::from(self.cell[1]) < 0.85)
    }
    pub fn centre(&self) -> [f64; 2] {
        [f64::from(self.cell[0]) + 0.5, f64::from(self.cell[2]) + 0.5]
    }
}

/// How far the air lets a player move sideways in `ticks` from rest: a held key adds 0.02 (a sprinter's
/// 0.026) a tick and the air keeps 0.91 of the speed. Steering past it would be a move no player makes.
pub fn shift_in(ticks: f64) -> f64 {
    let (mut v, mut d) = (0.0, 0.0);
    for _ in 0..ticks.max(0.0).floor() as u32 {
        v = (v + 0.026) * 0.91;
        d += v;
    }
    d
}

/// The column to pour on: `landing`, where the player would land, when water there saves it; else the
/// nearest of `around` that does, is no higher than it and at most 3 lower (the bucket reaches it, the fall
/// just goes on to it), and that the player can get over in `shift` blocks of sideways movement (over
/// it with the body, and, for a lower one, clear of the landing block, whose top would stop the fall);
/// the landing one if none. `at` is where the player is, horizontally.
pub fn choose(landing: Column, around: &[Column], at: [f64; 2], shift: f64) -> Column {
    if landing.saves() {
        return landing;
    }
    // A lower column costs a little, so a level one wins when about as near.
    let near = |c: &Column| (c.centre()[0] - at[0]).powi(2) + (c.centre()[1] - at[1]).powi(2) + 0.1 * (landing.top - c.top);
    let reachable = |c: &Column| {
        // Over the water's cell with any part of the 0.6 body: its centre within 0.8 of the cell's.
        let to = (c.centre()[0] - at[0]).abs().max((c.centre()[1] - at[1]).abs()) - 0.8;
        // Clear of the landing block: 0.8 from its centre, along the way to the column.
        let lc = landing.centre();
        let (dx, dz) = (c.cell[0] - landing.cell[0], c.cell[2] - landing.cell[2]);
        let done = (f64::from(dx.signum()) * (at[0] - lc[0])).max(f64::from(dz.signum()) * (at[1] - lc[1]));
        let clear = if c.top < landing.top - 0.01 { 0.8 - done } else { 0.0 };
        to.max(clear) <= shift
    };
    around
        .iter()
        .filter(|c| c.saves() && c.top <= landing.top + 0.01 && c.top >= landing.top - 3.0 && reachable(c))
        .min_by(|a, b| near(a).total_cmp(&near(b)))
        .copied()
        .unwrap_or(landing)
}

/// The horizontal velocity that brings the player from `at` to `to` in the ticks the fall has left
/// (at least one), at most `cap` a tick: also what keeps a fall in motion inside the water's column.
pub fn steer(at: [f64; 2], to: [f64; 2], ticks_left: f64, cap: f64) -> [f64; 2] {
    let n = ticks_left.max(1.0);
    let v = [(to[0] - at[0]) / n, (to[1] - at[1]) / n];
    let len = (v[0] * v[0] + v[1] * v[1]).sqrt();
    if len > cap { [v[0] / len * cap, v[1] / len * cap] } else { v }
}

/// The velocity after one tick of holding a movement key toward `want`: no more than the air's
/// acceleration (a sprinting player's 0.026) added to `cur`, so the server's physics sees a player.
pub fn accelerate(cur: [f64; 2], want: [f64; 2], most: f64) -> [f64; 2] {
    let d = [want[0] - cur[0], want[1] - cur[1]];
    let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
    if len <= most { want } else { [cur[0] + d[0] / len * most, cur[1] + d[1] / len * most] }
}

/// Milliseconds in the water (or on the ground) before the water goes back into the bucket: the server
/// resets a fall only in a tick of its own with the player in the water, and the client's ticks can go out in a
/// burst (two moves and the pickup 8 ms apart once, all inside one server tick: the landing then took the whole
/// fall). 150 ms is three server ticks.
pub const WET_MS: u64 = 150;
/// Ticks after the server acknowledged a pickup before it counts as missed: its block and slot updates
/// come in the same server tick as the acknowledgement or just after it.
pub const SETTLE_TICKS: u32 = 3;
/// A pickup the server never acknowledges is given up on after this many ticks.
pub const UNANSWERED_TICKS: u32 = 40;
/// Water that never shows up in its cell was refused (out of reach, a block in the way).
pub const NEVER_SEEN_TICKS: u32 = 40;
/// Clutch stops waiting to take its water back after this many ticks (30 s): the player may walk away and come back.
pub const GIVE_UP_TICKS: u32 = 600;

/// What to do this tick with the water Clutch poured.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Wait,
    /// Use the empty bucket on the water now.
    Take,
    /// The water is gone (taken back, or never there): Clutch is done with it.
    Done,
}

/// The pickup of the poured water. One use is in flight at a time: a second use sent before the server
/// answered the first would find the bucket full again and pour the water back out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pickup {
    /// Ticks since the pour.
    pub age: u32,
    /// The water was seen in its cell.
    pub seen: bool,
    /// When the player was first in the water or on the ground after the pour (ms).
    pub landed_at: Option<u64>,
    /// A pickup went (the client's slot may still show the full bucket until the server's update).
    pub tried: bool,
    /// The last use sent: its sequence, ticks since it went, ticks since the server acknowledged it.
    pub sent: Option<(i32, u32, Option<u32>)>,
}

impl Pickup {
    /// One tick: `water` = the water is in its cell in the client's world, `landed` = on the ground or in
    /// water, `acked` = the last sequence the server acknowledged, `reach` = the water is within the bucket's reach,
    /// `now` = the time in ms.
    pub fn tick(&mut self, water: bool, landed: bool, acked: Option<i32>, reach: bool, now: u64) -> Next {
        self.age += 1;
        if water {
            self.seen = true;
        }
        if (self.seen && !water) || (!self.seen && self.age > NEVER_SEEN_TICKS) || self.age > GIVE_UP_TICKS {
            return Next::Done;
        }
        if landed && self.landed_at.is_none() {
            self.landed_at = Some(now);
        }
        if let Some((seq, waited, answered)) = self.sent {
            let answered = match answered {
                Some(t) => Some(t + 1),
                None if acked.is_some_and(|a| a >= seq) => Some(0),
                None => None,
            };
            let waited = waited + 1;
            let settled = answered.is_some_and(|t| t >= SETTLE_TICKS) || (answered.is_none() && waited >= UNANSWERED_TICKS);
            if !settled {
                self.sent = Some((seq, waited, answered));
                return Next::Wait;
            }
            // Answered, and the water is still there: that use missed.
            self.sent = None;
        }
        let wet = self.landed_at.is_some_and(|t| now >= t + WET_MS);
        if self.seen && wet && reach { Next::Take } else { Next::Wait }
    }

    /// A use went with this sequence.
    pub fn sent(&mut self, seq: i32) {
        self.sent = Some((seq, 0, None));
        self.tried = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn col(cell: [i32; 3], top: f64, waterlogs: bool) -> Column {
        Column { cell, top, waterlogs, clear: true }
    }

    #[test]
    fn the_air_only_lets_the_velocity_change_by_a_key_press() {
        assert_eq!(accelerate([0.0, 0.0], [0.5, 0.0], 0.02), [0.02, 0.0]);
        assert_eq!(accelerate([0.1, 0.0], [0.11, 0.0], 0.02), [0.11, 0.0]);
        assert_eq!(accelerate([0.1, 0.0], [-0.1, 0.0], 0.02), [0.08, 0.0]);
    }

    #[test]
    fn timing() {
        assert!(pour_now(1.0, 0.8));
        assert!(pour_now(1.6, 1.0), "the server still saw the player 2.6 above");
        assert!(!pour_now(2.7, 1.0), "out of the bucket's reach");
        assert!(!pour_now(1.5, 1.65), "a fast fall is held first");
        assert!(!pour_now(0.0, 1.0));
        assert_eq!(slow_to_reach(3.7, -3.0), Some(-1.0));
        assert_eq!(slow_to_reach(3.7, -0.9), None);
        assert_eq!(slow_to_reach(20.0, -3.0), None, "far above: the fall is left alone");
    }

    #[test]
    fn what_holds_water_in_itself() {
        for id in ["minecraft:oak_stairs", "minecraft:stone_slab", "minecraft:oak_trapdoor", "minecraft:cobblestone_wall", "minecraft:chain", "minecraft:iron_bars", "minecraft:glass_pane", "minecraft:oak_fence", "minecraft:lantern", "minecraft:iron_chain"] {
            assert!(waterloggable(id), "{id}");
        }
        for id in ["minecraft:stone", "minecraft:dirt", "minecraft:oak_fence_gate", "minecraft:water", "minecraft:grass_block", "minecraft:sand"] {
            assert!(!waterloggable(id), "{id}");
        }
    }

    #[test]
    fn a_full_block_saves_and_a_stairs_upper_step_does_not() {
        assert!(col([0, 64, 0], 65.0, false).saves());
        assert!(!col([0, 64, 0], 65.0, true).saves(), "a stair's upper step stands above its water");
        assert!(col([0, 64, 0], 64.5, true).saves(), "a bottom slab is under its water");
        assert!(!Column { clear: false, ..col([0, 64, 0], 65.0, false) }.saves());
    }

    #[test]
    fn it_pours_on_a_neighbour_when_the_landing_block_would_not_save() {
        let stairs = col([0, 64, 0], 65.0, true);
        let stone = col([1, 64, 0], 65.0, false);
        let far = col([-2, 64, 0], 65.0, false);
        let pit = col([0, 59, 1], 60.0, false);
        let high = col([0, 65, 1], 66.0, false);
        assert_eq!(choose(stairs, &[far, stone, pit, high], [0.5, 0.5], 2.0), stone, "the nearest that saves, not above it");
        assert_eq!(choose(stairs, &[pit, high], [0.5, 0.5], 2.0), stairs, "nothing in reach: the landing block");
        assert_eq!(choose(stone, &[far], [0.5, 0.5], 2.0), stone);
    }

    #[test]
    fn a_neighbour_is_only_chosen_when_the_air_lets_the_player_reach_it() {
        let stairs = col([0, 64, 0], 65.0, true);
        let lower = col([0, 63, 1], 64.0, false);
        assert_eq!(choose(stairs, &[lower], [0.5, 0.5], 1.5), lower);
        assert_eq!(choose(stairs, &[lower], [0.5, 0.5], 0.3), stairs, "no time to clear the stairs");
        assert_eq!(choose(stairs, &[lower], [0.5, 0.9], 0.5), lower, "already half way");
        assert!(shift_in(10.0) > 1.0 && shift_in(3.0) < 0.2 && shift_in(0.0) == 0.0);
    }

    #[test]
    fn steering_is_capped_and_arrives() {
        assert_eq!(steer([0.0, 0.0], [1.0, 0.0], 2.0, 0.6), [0.5, 0.0]);
        let v = steer([0.0, 0.0], [3.0, 4.0], 1.0, 0.5);
        assert!(((v[0] * v[0] + v[1] * v[1]).sqrt() - 0.5).abs() < 1e-9);
        assert_eq!(steer([1.0, 1.0], [1.0, 1.0], 0.0, 0.5), [0.0, 0.0]);
    }

    /// One tick each 50 ms from `t`.
    fn run(p: &mut Pickup, t: &mut u64, water: bool, landed: bool, acked: Option<i32>, reach: bool) -> Next {
        *t += 50;
        p.tick(water, landed, acked, reach, *t)
    }

    #[test]
    fn the_water_is_taken_soon_after_landing_and_once_at_a_time() {
        let (mut p, t) = (Pickup::default(), &mut 0);
        assert_eq!(run(&mut p, t, false, false, None, true), Next::Wait, "still falling");
        for _ in 0..3 {
            assert_eq!(run(&mut p, t, true, true, None, true), Next::Wait, "the server must see the player in the water first");
        }
        assert_eq!(run(&mut p, t, true, true, None, true), Next::Take);
        p.sent(7);
        for _ in 0..10 {
            assert_eq!(run(&mut p, t, true, true, Some(6), true), Next::Wait, "no second use before the first is answered");
        }
        assert_eq!(run(&mut p, t, true, true, Some(7), true), Next::Wait);
        assert_eq!(run(&mut p, t, false, true, Some(7), true), Next::Done, "the water is gone");
    }

    #[test]
    fn a_burst_of_client_ticks_does_not_hurry_the_pickup() {
        let mut p = Pickup::default();
        for k in 0..6 {
            assert_eq!(p.tick(true, true, None, true, 1000 + k * 8), Next::Wait, "ticks 8 ms apart");
        }
        assert_eq!(p.tick(true, true, None, true, 1000 + WET_MS), Next::Take);
    }

    #[test]
    fn a_missed_use_is_tried_again_once_the_answer_is_in() {
        let (mut p, t) = (Pickup { seen: true, landed_at: Some(0), ..Pickup::default() }, &mut 1000);
        p.sent(3);
        assert_eq!(run(&mut p, t, true, true, Some(3), true), Next::Wait);
        for _ in 0..SETTLE_TICKS - 1 {
            assert_eq!(run(&mut p, t, true, true, Some(3), true), Next::Wait);
        }
        assert_eq!(run(&mut p, t, true, true, Some(3), true), Next::Take);
    }

    #[test]
    fn out_of_reach_it_waits_for_the_player_to_come_back() {
        let (mut p, t) = (Pickup { seen: true, landed_at: Some(0), ..Pickup::default() }, &mut 1000);
        for _ in 0..100 {
            assert_eq!(run(&mut p, t, true, true, None, false), Next::Wait);
        }
        assert_eq!(run(&mut p, t, true, true, None, true), Next::Take);
        let mut p = Pickup { seen: true, landed_at: Some(0), age: GIVE_UP_TICKS, ..Pickup::default() };
        assert_eq!(run(&mut p, t, true, true, None, false), Next::Done);
    }

    #[test]
    fn water_that_never_came_ends_it() {
        let (mut p, t) = (Pickup::default(), &mut 0);
        for _ in 0..NEVER_SEEN_TICKS {
            assert_eq!(run(&mut p, t, false, true, None, true), Next::Wait);
        }
        assert_eq!(run(&mut p, t, false, true, None, true), Next::Done);
    }

    #[test]
    fn the_fall_is_held_inside_the_water() {
        // From just over the water a one-block step would land at once: it stops half a block over the floor.
        assert!(ease_into_water(101.95, -1.0, 101.0, false).is_some_and(|v| (v + 0.45).abs() < 1e-9));
        assert_eq!(ease_into_water(104.0, -1.0, 101.0, false), None, "still above it");
        assert_eq!(ease_into_water(101.3, -0.8, 101.0, true), Some(-IN_WATER_SPEED));
        assert_eq!(ease_into_water(101.3, -0.1, 101.0, true), None);
        assert_eq!(ease_into_water(101.2, -1.0, 101.0, false), None, "not pushed up");
    }
}
