//! Free Look: while the module is on (its key held, by default left Alt), the mouse turns only the
//! camera; the body keeps its way, so running, aiming and where blows land stay where the player
//! faced. Let go, and the view swings back in front of the player. The server sees the body's yaw
//! and pitch only.
//!
//! The view goes third person while looking (back by default) and has a sensitivity of its own; the
//! turn is limited and eases back.

use crate::{
    module::{Category, Info},
    setting::Setting,
};
use std::time::Instant;

pub const ID: &str = "free_look";

/// Degrees a mouse unit turns (`Entity.turn`).
const DEGREES_PER_UNIT: f64 = 0.15;
/// Below this, in degrees, the view is back.
const SNAP: f32 = 0.05;

pub const TURN_MODES: &[&str] = &["camera", "player"];
pub const LIMITS: &[&str] = &["90", "135", "180", "unlimited"];
pub const AXES: &[&str] = &["both", "yaw", "pitch"];
pub const BACKS: &[&str] = &["instant", "fast", "smooth"];
pub const PERSPECTIVES: &[&str] = &["unchanged", "first", "back", "front"];

pub fn info() -> Info {
    Info::new(
        ID,
        "Free Look",
        Category::Render,
        "The mouse turns either the camera or the player underneath a locked camera while held.",
    )
    .bind("lalt")
    .hold()
    .safe()
    .setting(
        Setting::choice("turn_mode", "Turn mode", TURN_MODES, "camera")
            .help("Camera: orbits the camera around you. Player: rotates your player under the locked camera."),
    )
    .setting(
        Setting::choice("perspective", "Perspective", PERSPECTIVES, "back")
            .help("The view while looking around; it comes back after."),
    )
    .setting(Setting::float("sensitivity", "Sensitivity", 1.0, 0.1, 2.0, 0.05).help("How fast the view turns."))
    .setting(
        Setting::choice("limit", "Turn limit", LIMITS, "180")
            .help("How far the view turns left or right of the body, in degrees."),
    )
    .setting(Setting::choice("axes", "Axes", AXES, "both").help("Which axes Free Look turns."))
    .setting(Setting::bool("invert_x", "Invert X", false))
    .setting(Setting::bool("invert_y", "Invert Y", false))
    .setting(Setting::bool("arrows", "Arrow keys", false).help("Orbit the view with arrow keys while held."))
    .setting(
        Setting::float("arrow_speed", "Arrow speed", 120.0, 20.0, 360.0, 5.0)
            .unit(" °/s")
            .shown_when("arrows", &["on"]),
    )
    .setting(
        Setting::choice("back", "Return", BACKS, "fast")
            .help("How the view comes back in front when the key is let go."),
    )
}

/// The share of the turn left after one second (exponential) for a `back` choice.
fn per_second(back: &str) -> f32 {
    match back {
        "instant" => 0.0,
        "smooth" => 1.0e-6,
        _ => 1.0e-12,
    }
}

/// The head's turn from the body, in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub held: bool,
    pub yaw: f32,
    pub pitch: f32,
    /// Multiplies the mouse's turn.
    pub sensitivity: f32,
    last: Option<Instant>,
}

impl Default for Look {
    fn default() -> Look {
        Look { held: false, yaw: 0.0, pitch: 0.0, sensitivity: 1.0, last: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnMode {
    Camera,
    Player,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axes {
    Both,
    Yaw,
    Pitch,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TurnOpts {
    pub mode: TurnMode,
    pub limit: Option<f32>,
    pub axes: Axes,
    pub invert_x: bool,
    pub invert_y: bool,
}

impl Default for TurnOpts {
    fn default() -> Self {
        Self { mode: TurnMode::Camera, limit: Some(180.0), axes: Axes::Both, invert_x: false, invert_y: false }
    }
}

impl TurnOpts {
    pub fn from(r: &crate::registry::Registry) -> Self {
        let mode = if r.choice(ID, "turn_mode") == "player" { TurnMode::Player } else { TurnMode::Camera };
        let limit = match r.choice(ID, "limit") {
            "unlimited" => None,
            other => Some(other.parse().unwrap_or(180.0)),
        };
        let axes = match r.choice(ID, "axes") {
            "yaw" => Axes::Yaw,
            "pitch" => Axes::Pitch,
            _ => Axes::Both,
        };
        Self { mode, limit, axes, invert_x: r.bool(ID, "invert_x"), invert_y: r.bool(ID, "invert_y") }
    }
}

impl Look {
    /// A turn of the mouse (`Entity.turn` units, `y` down positive) while the body looks at
    /// `body_pitch`, the head turning at most `limit` degrees either way: true when the head
    /// took it, so the body does not.
    pub fn turn(&mut self, x: f64, y: f64, body_pitch: f32, limit: f32) -> bool {
        self.turn_opts(x, y, body_pitch, TurnOpts { limit: Some(limit), ..TurnOpts::default() })
    }

    /// Extended Free Look turn supporting `turn_mode` (camera orbit vs player turn under locked camera),
    /// optional unlimited yaw, axis lock, and X/Y inversion.
    pub fn turn_opts(&mut self, x: f64, y: f64, body_pitch: f32, opts: TurnOpts) -> bool {
        if !self.held {
            return false;
        }
        let mut dx = (x * f64::from(self.sensitivity) * DEGREES_PER_UNIT) as f32;
        let mut dy = (y * f64::from(self.sensitivity) * DEGREES_PER_UNIT) as f32;
        if opts.invert_x {
            dx = -dx;
        }
        if opts.invert_y {
            dy = -dy;
        }
        match opts.axes {
            Axes::Yaw => dy = 0.0,
            Axes::Pitch => dx = 0.0,
            Axes::Both => {}
        }
        let sign = if opts.mode == TurnMode::Player { -1.0 } else { 1.0 };
        let nyaw = self.yaw + sign * dx;
        self.yaw = match opts.limit {
            Some(lim) => nyaw.clamp(-lim, lim),
            None => nyaw,
        };
        let pitch = (body_pitch + self.pitch + sign * dy).clamp(-90.0, 90.0);
        self.pitch = pitch - body_pitch;
        opts.mode == TurnMode::Camera
    }

    /// Steps the camera angle by explicit degrees (used for arrow-key orbiting).
    pub fn nudge_deg(&mut self, dyaw: f32, dpitch: f32, body_pitch: f32, opts: TurnOpts) {
        if !self.held {
            return;
        }
        let dx = if opts.axes == Axes::Pitch {
            0.0
        } else if opts.invert_x {
            -dyaw
        } else {
            dyaw
        };
        let dy = if opts.axes == Axes::Yaw {
            0.0
        } else if opts.invert_y {
            -dpitch
        } else {
            dpitch
        };
        let nyaw = self.yaw + dx;
        self.yaw = match opts.limit {
            Some(lim) => nyaw.clamp(-lim, lim),
            None => nyaw,
        };
        let pitch = (body_pitch + self.pitch + dy).clamp(-90.0, 90.0);
        self.pitch = pitch - body_pitch;
    }

    /// `seconds` later: a head let go swings back toward the body, as `back` says.
    pub fn settle(&mut self, seconds: f32, back: &str) {
        if self.held {
            return;
        }
        let left = per_second(back).powf(seconds.clamp(0.0, 1.0));
        self.yaw *= left;
        self.pitch *= left;
        if self.yaw.abs() < SNAP && self.pitch.abs() < SNAP {
            self.yaw = 0.0;
            self.pitch = 0.0;
        }
    }

    /// Once a frame: the time since the last one, settled.
    pub fn frame(&mut self, back: &str) {
        let now = Instant::now();
        let seconds = self.last.map_or(0.0, |t| now.duration_since(t).as_secs_f32().min(0.25));
        self.last = Some(now);
        self.settle(seconds, back);
    }

    pub fn turned(&self) -> bool {
        self.yaw != 0.0 || self.pitch != 0.0
    }
}

/// Minecraft's forward vector for a yaw and pitch in degrees.
fn forward(yaw: f32, pitch: f32) -> [f64; 3] {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
}

/// The camera at `position` looking `yaw`/`pitch`, the head turned by `look`. In first person it
/// only turns; in third person it also circles the player's `eye` at the same distance, so the
/// player stays in view.
pub fn posed(eye: [f64; 3], position: [f64; 3], yaw: f32, pitch: f32, look: &Look) -> ([f64; 3], f32, f32) {
    let yaw2 = yaw + look.yaw;
    let pitch2 = (pitch + look.pitch).clamp(-90.0, 90.0);
    let d = (0..3).map(|i| (position[i] - eye[i]).powi(2)).sum::<f64>().sqrt();
    if d < 1.0e-3 {
        return (position, yaw2, pitch2);
    }
    let f = forward(yaw2, pitch2);
    (std::array::from_fn(|i| eye[i] - f[i] * d), yaw2, pitch2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_body_turns_unless_held_and_the_head_only_so_far() {
        let mut l = Look::default();
        assert!(!l.turn(100.0, 0.0, 0.0, 135.0));
        l.held = true;
        assert!(l.turn(100.0, -20.0, 0.0, 135.0));
        assert!((l.yaw - 15.0).abs() < 1e-4 && (l.pitch + 3.0).abs() < 1e-4);
        l.turn(10_000.0, 10_000.0, 30.0, 135.0);
        assert_eq!(l.yaw, 135.0);
        assert!((l.pitch - 60.0).abs() < 1e-4, "pitch {} keeps the view at 90", l.pitch);
    }

    #[test]
    fn let_go_it_swings_back() {
        let mut l = Look { held: true, yaw: 90.0, pitch: 20.0, last: None, sensitivity: 1.0 };
        l.settle(0.5, "fast");
        assert_eq!((l.yaw, l.pitch), (90.0, 20.0), "held, it stays");
        l.held = false;
        l.settle(0.05, "fast");
        assert!(l.yaw < 90.0 && l.yaw > 0.0);
        l.settle(0.3, "fast");
        assert!(!l.turned());
        let mut i = Look { held: false, yaw: 90.0, pitch: 20.0, last: None, sensitivity: 1.0 };
        i.settle(0.0001, "instant");
        assert!(!i.turned());
    }

    #[test]
    fn first_person_turns_and_third_person_circles() {
        let look = Look { held: true, yaw: 30.0, pitch: -10.0, last: None, sensitivity: 1.0 };
        assert_eq!(posed([1.0, 2.0, 3.0], [1.0, 2.0, 3.0], 10.0, 5.0, &look), ([1.0, 2.0, 3.0], 40.0, -5.0));
        let eye = [0.0, 64.0, 0.0];
        let behind = [0.0, 64.0, -4.0];
        let look = Look { held: true, yaw: 90.0, pitch: 0.0, last: None, sensitivity: 1.0 };
        let (p, y, _) = posed(eye, behind, 0.0, 0.0, &look);
        assert_eq!(y, 90.0);
        assert!((p[0] - 4.0).abs() < 1e-9 && (p[1] - 64.0).abs() < 1e-9 && p[2].abs() < 1e-9, "{p:?}");
    }

    #[test]
    fn player_mode_and_unlimited_yaw_work() {
        let mut l = Look { held: true, ..Look::default() };
        let opts = TurnOpts { mode: TurnMode::Player, limit: None, axes: Axes::Both, invert_x: true, invert_y: false };
        // Player mode lets Horizon rotate the body (returns false) and shifts Look opposite to keep camera fixed.
        assert!(!l.turn_opts(100.0, 0.0, 0.0, opts));
        assert!((l.yaw - 15.0).abs() < 1e-4, "invert_x inverts negated delta -> +15 deg, got {}", l.yaw);
        // Unlimited yaw goes past 180 deg.
        l.turn_opts(-3000.0, 0.0, 0.0, TurnOpts { mode: TurnMode::Camera, limit: None, ..TurnOpts::default() });
        assert!(l.yaw.abs() > 200.0);
    }
}
