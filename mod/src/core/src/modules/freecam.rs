//! Freecam: the camera leaves the player and flies on its own (W A S D where it looks, jump up,
//! sneak down, sprint faster, the wheel sets the speed) while the player stands still, turns no way
//! and clicks nothing, seen from outside. Only this client's picture moves: the server sees a
//! player who stays put.
//!
//! Interacting from the camera with the player turned to its target, a vertical speed of its own,
//! leaving on damage, death, teleport or movement, staying sneaking.

use crate::{
    module::{Category, Info},
    setting::Setting,
};
use std::time::Instant;

pub const ID: &str = "freecam";
pub const CANCEL_ON: &[&str] = &["damage", "death", "teleport", "move"];

/// Degrees a mouse unit turns (`Entity.turn`).
const DEGREES_PER_UNIT: f64 = 0.15;
pub const MIN_SPEED: f64 = 1.0;
pub const MAX_SPEED: f64 = 100.0;
/// One wheel step multiplies the speed by this.
const SPEED_STEP: f64 = 1.25;
/// How quickly the camera takes the speed asked of it (per second, exponential): it starts and
/// stops in about a tenth of a second.
const EASE: f64 = 14.0;

pub fn info() -> Info {
    Info::new(ID, "Freecam", Category::Render, "The camera flies away from the player, who stays where they are.")
        .bind("f4")
        .safe()
        .setting(
            Setting::float("speed", "Speed", 10.0, MIN_SPEED, MAX_SPEED, 0.5)
                .unit(" b/s")
                .help("Blocks a second; the wheel changes it while flying."),
        )
        .setting(
            Setting::float("vspeed", "Vertical speed", 10.0, MIN_SPEED, MAX_SPEED, 0.5)
                .unit(" b/s")
                .help("Up and down (jump, sneak)."),
        )
        .setting(
            Setting::float("fast", "Sprint ×", 3.0, 1.0, 10.0, 0.5)
                .help("The sprint key multiplies the speed by this."),
        )
        .setting(
            Setting::bool("wheel", "Wheel sets speed", true)
                .help("The mouse wheel changes the speed, not the hotbar slot."),
        )
        .setting(
            Setting::bool("interact", "Interact", true)
                .help("Attack and use act on what the camera looks at, when the player can reach it."),
        )
        .setting(
            Setting::bool("look_at", "Look at", true)
                .help("The player turns to what the camera looks at, so it can be reached.")
                .shown_when("interact", &["on"]),
        )
        .setting(Setting::multi("cancel_on", "Leave on", CANCEL_ON, &["death"]).help("What ends the flight."))
        .setting(
            Setting::bool("keep_sneak", "Keep sneaking", true)
                .help("A player who sneaked before flying stays sneaking."),
        )
}

/// `steps` of the wheel (up faster) from `speed`: the new speed.
pub fn wheel(speed: f64, steps: f64) -> f64 {
    (speed * SPEED_STEP.powf(steps)).clamp(MIN_SPEED, MAX_SPEED)
}

/// The movement keys held: each -1, 0 or 1 (`strafe` left positive, as the game's).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    pub forward: f32,
    pub strafe: f32,
    pub up: f32,
    pub fast: bool,
}

/// Minecraft's forward vector for a yaw and pitch in degrees.
pub fn forward(yaw: f32, pitch: f32) -> [f64; 3] {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
}

/// The free camera.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cam {
    pub position: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    velocity: [f64; 3],
}

impl Cam {
    pub fn new(position: [f64; 3], yaw: f32, pitch: f32) -> Cam {
        Cam { position, yaw, pitch, velocity: [0.0; 3] }
    }

    /// A turn of the mouse (`Entity.turn` units, `y` down positive).
    pub fn turn(&mut self, x: f64, y: f64) {
        self.yaw += (x * DEGREES_PER_UNIT) as f32;
        self.pitch = (self.pitch + (y * DEGREES_PER_UNIT) as f32).clamp(-90.0, 90.0);
    }

    /// `seconds` of flight with `input` held at `speed` blocks a second (`vspeed` up and down,
    /// `fast` times both with sprint): forward goes where the camera looks, up and down too;
    /// strafing stays level.
    pub fn step(&mut self, input: Input, speed: f64, vspeed: f64, fast: f64, seconds: f64) {
        let seconds = seconds.clamp(0.0, 0.25);
        let f = forward(self.yaw, self.pitch);
        let yaw = f64::from(self.yaw).to_radians();
        let left = [yaw.cos(), 0.0, yaw.sin()];
        let (fw, st, up) = (f64::from(input.forward), f64::from(input.strafe), f64::from(input.up));
        let mut wanted: [f64; 3] = std::array::from_fn(|i| f[i] * fw + left[i] * st);
        let len = wanted.iter().map(|v| v * v).sum::<f64>().sqrt();
        let boost = if input.fast { fast } else { 1.0 };
        if len > 1.0e-9 {
            wanted = wanted.map(|v| v / len.max(1.0) * speed * boost);
        }
        wanted[1] += up * vspeed * boost;
        let k = 1.0 - (-EASE * seconds).exp();
        for (i, &want) in wanted.iter().enumerate() {
            self.velocity[i] += (want - self.velocity[i]) * k;
            if self.velocity[i].abs() < 1.0e-4 && want == 0.0 {
                self.velocity[i] = 0.0;
            }
            self.position[i] += self.velocity[i] * seconds;
        }
    }
}

/// Why the flight ends now, if it does: `cancel_on` holds the chosen reasons.
pub fn leave(
    cancel_on: &[&str],
    health: f32,
    was: f32,
    dead: bool,
    teleported: bool,
    moved: f64,
) -> Option<&'static str> {
    let on = |r: &str| cancel_on.contains(&r);
    if dead {
        // Death always ends it (the camera cannot stay with no player); the choice is whether
        // Freecam stays on for the next life.
        return Some("death");
    }
    if on("damage") && health < was - 0.01 {
        return Some("damage");
    }
    if on("teleport") && teleported {
        return Some("teleport");
    }
    if on("move") && moved > 0.05 {
        return Some("move");
    }
    None
}

/// The point a look from the camera should aim the player at, given the camera's hit `point`:
/// a little past it along the ray, so the player's own ray lands on the same block.
pub fn aim_point(point: [f64; 3], dir: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| point[i] + dir[i] * 0.05)
}

/// Yaw and pitch (degrees, Minecraft's) from `eye` to `at`.
pub fn look_at(eye: [f64; 3], at: [f64; 3]) -> (f32, f32) {
    let d = [at[0] - eye[0], at[1] - eye[1], at[2] - eye[2]];
    let flat = (d[0] * d[0] + d[2] * d[2]).sqrt();
    let yaw = (-d[0]).atan2(d[2]).to_degrees();
    let pitch = (-d[1]).atan2(flat).to_degrees();
    (yaw as f32, pitch as f32)
}

/// What Freecam remembers.
#[derive(Default)]
pub struct State {
    /// The camera, while it flies.
    pub cam: Option<Cam>,
    /// The dimension it flies in: another one ends the flight.
    pub dimension: String,
    /// The player's health and position when the flight began (for Leave on).
    pub health: f32,
    pub origin: [f64; 3],
    /// The player sneaked when the flight began.
    pub sneaking: bool,
    /// A teleport from the server came (for Leave on).
    pub teleported: bool,
    last: Option<Instant>,
}

impl State {
    pub fn start(&mut self, cam: Cam, dimension: &str) {
        self.cam = Some(cam);
        self.dimension = dimension.to_owned();
        self.teleported = false;
        self.last = Some(Instant::now());
    }

    pub fn stop(&mut self) -> bool {
        self.last = None;
        self.cam.take().is_some()
    }

    /// The time since the last frame, in seconds (none on the first).
    pub fn frame(&mut self) -> f64 {
        let now = Instant::now();
        let seconds = self.last.map_or(0.0, |t| now.duration_since(t).as_secs_f64());
        self.last = Some(now);
        seconds
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELD: Input = Input { forward: 1.0, strafe: 0.0, up: 0.0, fast: false };

    #[test]
    fn it_flies_where_it_looks_at_its_speed() {
        let mut c = Cam::new([0.0, 64.0, 0.0], 0.0, 0.0);
        for _ in 0..120 {
            c.step(HELD, 10.0, 10.0, 3.0, 1.0 / 60.0);
        }
        assert!(c.position[2] > 17.0 && c.position[2] < 20.0, "about 10 blocks a second: {:?}", c.position);
        assert!(c.position[0].abs() < 1e-9 && (c.position[1] - 64.0).abs() < 1e-9);
        let mut c = Cam::new([0.0, 64.0, 0.0], 0.0, 90.0);
        c.step(HELD, 10.0, 10.0, 3.0, 0.25);
        assert!(c.position[1] < 64.0, "looking down, forward goes down");
    }

    #[test]
    fn it_starts_and_stops_smoothly() {
        let mut c = Cam::new([0.0; 3], 0.0, 0.0);
        c.step(HELD, 10.0, 10.0, 3.0, 1.0 / 60.0);
        assert!(c.position[2] > 0.0 && c.position[2] < 10.0 / 60.0, "not at full speed at once");
        for _ in 0..60 {
            c.step(HELD, 10.0, 10.0, 3.0, 1.0 / 60.0);
        }
        let at = c.position[2];
        for _ in 0..120 {
            c.step(Input::default(), 10.0, 10.0, 3.0, 1.0 / 60.0);
        }
        let stopped = c.position[2];
        assert!(stopped > at && stopped - at < 1.5, "it glides a little: {}", stopped - at);
        c.step(Input::default(), 10.0, 10.0, 3.0, 1.0);
        assert_eq!(c.position[2], stopped, "and then stays");
    }

    #[test]
    fn diagonals_are_no_faster_and_sprint_multiplies() {
        let mut a = Cam::new([0.0; 3], 0.0, 0.0);
        let mut b = Cam::new([0.0; 3], 0.0, 0.0);
        let diagonal = Input { forward: 1.0, strafe: 1.0, up: 0.0, fast: false };
        for _ in 0..600 {
            a.step(diagonal, 10.0, 10.0, 3.0, 1.0 / 60.0);
            b.step(Input { fast: true, ..HELD }, 10.0, 10.0, 3.0, 1.0 / 60.0);
        }
        let d = a.position.iter().map(|v| v * v).sum::<f64>().sqrt();
        assert!(d < 101.0 && d > 95.0, "no faster on a diagonal: {d}");
        assert!(a.position[0] > 0.0, "strafe left goes east facing south");
        assert!(b.position[2] > 290.0, "sprint triples it: {}", b.position[2]);
    }

    #[test]
    fn vertical_speed_is_its_own() {
        let mut c = Cam::new([0.0; 3], 0.0, 0.0);
        for _ in 0..600 {
            c.step(Input { up: 1.0, ..Input::default() }, 10.0, 2.0, 3.0, 1.0 / 60.0);
        }
        assert!(c.position[1] > 19.0 && c.position[1] < 20.5, "{:?}", c.position);
    }

    #[test]
    fn leaving_follows_the_choice_and_looking_aims_right() {
        assert_eq!(leave(&["death"], 10.0, 20.0, false, true, 3.0), None);
        assert_eq!(leave(&["damage"], 19.0, 20.0, false, false, 0.0), Some("damage"));
        assert_eq!(leave(&["teleport", "move"], 20.0, 20.0, false, false, 0.2), Some("move"));
        assert_eq!(leave(&[], 20.0, 20.0, true, false, 0.0), Some("death"));
        let (yaw, pitch) = look_at([0.0, 0.0, 0.0], [0.0, 0.0, 5.0]);
        assert!(yaw.abs() < 1e-4 && pitch.abs() < 1e-4, "south is yaw 0");
        let (yaw, pitch) = look_at([0.0, 0.0, 0.0], [-5.0, -5.0, 0.0]);
        assert!((yaw - 90.0).abs() < 1e-3 && (pitch - 45.0).abs() < 1e-3, "{yaw} {pitch}");
    }

    #[test]
    fn the_head_turns_but_not_over_and_the_wheel_stays_in_range() {
        let mut c = Cam::new([0.0; 3], 0.0, 0.0);
        c.turn(100.0, 10_000.0);
        assert_eq!((c.yaw, c.pitch), (15.0, 90.0));
        assert!(wheel(10.0, 1.0) > 10.0);
        assert_eq!(wheel(10.0, 1000.0), MAX_SPEED);
        assert_eq!(wheel(10.0, -1000.0), MIN_SPEED);
    }
}
