//! Freecam: the camera leaves the player and flies on its own (W A S D where it looks, jump up,
//! sneak down, sprint faster, the wheel sets the speed) while the player stands still, turns no
//! way and clicks nothing, seen from outside. Only this client's picture moves: the server sees a
//! player who stays put.
//!

use crate::{
    module::{Category, Info},
    setting::Setting,
};
use std::time::Instant;

pub const ID: &str = "freecam";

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
        .setting(Setting::float("speed", "Speed", 10.0, MIN_SPEED, MAX_SPEED, 0.5).unit(" b/s").help("Blocks a second; the wheel changes it while flying."))
        .setting(Setting::float("fast", "Sprint ×", 3.0, 1.0, 10.0, 0.5).help("The sprint key multiplies the speed by this."))
        .setting(Setting::bool("wheel", "Wheel sets speed", true).help("The mouse wheel changes the speed, not the hotbar slot."))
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

    /// `seconds` of flight with `input` held at `speed` blocks a second (`fast` times that with
    /// sprint): forward goes where the camera looks, up and down too; strafing stays level.
    pub fn step(&mut self, input: Input, speed: f64, fast: f64, seconds: f64) {
        let seconds = seconds.clamp(0.0, 0.25);
        let f = forward(self.yaw, self.pitch);
        let yaw = f64::from(self.yaw).to_radians();
        let left = [yaw.cos(), 0.0, yaw.sin()];
        let (fw, st, up) = (f64::from(input.forward), f64::from(input.strafe), f64::from(input.up));
        let mut wanted: [f64; 3] = std::array::from_fn(|i| f[i] * fw + left[i] * st + if i == 1 { up } else { 0.0 });
        let len = wanted.iter().map(|v| v * v).sum::<f64>().sqrt();
        let speed = speed * if input.fast { fast } else { 1.0 };
        if len > 1.0e-9 {
            wanted = wanted.map(|v| v / len.max(1.0) * speed);
        }
        let k = 1.0 - (-EASE * seconds).exp();
        for i in 0..3 {
            self.velocity[i] += (wanted[i] - self.velocity[i]) * k;
            if self.velocity[i].abs() < 1.0e-4 && wanted[i] == 0.0 {
                self.velocity[i] = 0.0;
            }
            self.position[i] += self.velocity[i] * seconds;
        }
    }
}

/// What Freecam remembers.
#[derive(Default)]
pub struct State {
    /// The camera, while it flies.
    pub cam: Option<Cam>,
    /// The dimension it flies in: another one ends the flight.
    pub dimension: String,
    last: Option<Instant>,
}

impl State {
    pub fn start(&mut self, cam: Cam, dimension: &str) {
        self.cam = Some(cam);
        self.dimension = dimension.to_owned();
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
            c.step(HELD, 10.0, 3.0, 1.0 / 60.0);
        }
        assert!(c.position[2] > 17.0 && c.position[2] < 20.0, "about 10 blocks a second: {:?}", c.position);
        assert!(c.position[0].abs() < 1e-9 && (c.position[1] - 64.0).abs() < 1e-9);
        let mut c = Cam::new([0.0, 64.0, 0.0], 0.0, 90.0);
        c.step(HELD, 10.0, 3.0, 0.25);
        assert!(c.position[1] < 64.0, "looking down, forward goes down");
    }

    #[test]
    fn it_starts_and_stops_smoothly() {
        let mut c = Cam::new([0.0; 3], 0.0, 0.0);
        c.step(HELD, 10.0, 3.0, 1.0 / 60.0);
        assert!(c.position[2] > 0.0 && c.position[2] < 10.0 / 60.0, "not at full speed at once");
        for _ in 0..60 {
            c.step(HELD, 10.0, 3.0, 1.0 / 60.0);
        }
        let at = c.position[2];
        for _ in 0..120 {
            c.step(Input::default(), 10.0, 3.0, 1.0 / 60.0);
        }
        let stopped = c.position[2];
        assert!(stopped > at && stopped - at < 1.5, "it glides a little: {}", stopped - at);
        c.step(Input::default(), 10.0, 3.0, 1.0);
        assert_eq!(c.position[2], stopped, "and then stays");
    }

    #[test]
    fn diagonals_are_no_faster_and_sprint_multiplies() {
        let mut a = Cam::new([0.0; 3], 0.0, 0.0);
        let mut b = Cam::new([0.0; 3], 0.0, 0.0);
        let diagonal = Input { forward: 1.0, strafe: 1.0, up: 1.0, fast: false };
        for _ in 0..600 {
            a.step(diagonal, 10.0, 3.0, 1.0 / 60.0);
            b.step(Input { fast: true, ..HELD }, 10.0, 3.0, 1.0 / 60.0);
        }
        let d = a.position.iter().map(|v| v * v).sum::<f64>().sqrt();
        assert!(d < 101.0 && d > 95.0, "no faster on a diagonal: {d}");
        assert!(a.position[0] > 0.0, "strafe left goes east facing south");
        assert!(b.position[2] > 290.0, "sprint triples it: {}", b.position[2]);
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
