//! Auto Rod: a player in front of you within range gets a fishing rod cast at them (the bobber's
//! hit knocks them back and breaks their combo), reeled in after a moment, and your slot is
//! given back (range, pull ticks, cooldown, min health, max enemies).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_rod";

pub fn info() -> Info {
    Info::new(ID, "Auto Rod", Category::Combat, "Casts a fishing rod at players coming at you.")
        .setting(Setting::float("min_range", "Min range", 3.5, 0.0, 10.0, 0.5).unit("blocks"))
        .setting(Setting::float("max_range", "Max range", 8.0, 2.0, 20.0, 0.5).unit("blocks"))
        .setting(
            Setting::float("angle", "Max angle", 25.0, 5.0, 90.0, 5.0)
                .unit("°")
                .help("How far off your view the target may be."),
        )
        .setting(Setting::int("pull", "Pull after", 8, 2, 40).unit("ticks"))
        .setting(Setting::int("cooldown", "Cooldown", 20, 0, 100).unit("ticks"))
        .setting(Setting::bool("friends", "Skip friends", true))
}

/// The angle in degrees between the view `(yaw, pitch)` and the direction from `eye` to `at`.
pub fn off_view(yaw: f32, pitch: f32, eye: [f64; 3], at: [f64; 3]) -> f64 {
    let d = [at[0] - eye[0], at[1] - eye[1], at[2] - eye[2]];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if len < 1e-9 {
        return 0.0;
    }
    let (y, p) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    let look = [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()];
    let dot = (look[0] * d[0] + look[1] * d[1] + look[2] * d[2]) / len;
    dot.clamp(-1.0, 1.0).acos().to_degrees()
}

/// Where Auto Rod is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Idle,
    /// Cast: reeled in after these ticks; the slot held before.
    Cast(u32, usize),
    Cooling(u32),
}

#[cfg(test)]
mod tests {
    #[test]
    fn angle_off_the_view() {
        // Yaw 0 looks along +z.
        assert!(super::off_view(0.0, 0.0, [0.0; 3], [0.0, 0.0, 5.0]) < 1e-6);
        assert!((super::off_view(0.0, 0.0, [0.0; 3], [5.0, 0.0, 0.0]) - 90.0).abs() < 1e-6);
    }
}
