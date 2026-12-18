//! Auto Wasp: while you glide, you fly straight at the nearest target (horizontal and vertical
//! speed, avoid landing, predict movement, only friends, the offset, off when the target is lost).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_wasp";

pub fn info() -> Info {
    Info::new(ID, "Auto Wasp", Category::Movement, "Glides straight at the nearest target.")
        .setting(Setting::float("range", "Range", 64.0, 8.0, 256.0, 4.0).unit(" m"))
        .setting(Setting::float("horizontal", "Horizontal speed", 2.0, 0.1, 5.0, 0.1).unit(" b/t"))
        .setting(Setting::float("vertical", "Vertical speed", 1.0, 0.1, 5.0, 0.1).unit(" b/t"))
        .setting(Setting::float("offset", "Height over the target", 0.0, -5.0, 10.0, 0.5).unit(" m"))
        .setting(
            Setting::bool("avoid_landing", "Avoid landing", true)
                .help("Stays a little over a target that stands on the ground."),
        )
        .setting(Setting::bool("predict", "Predict movement", true))
        .setting(Setting::bool("friends", "Only friends", false))
        .setting(Setting::bool("mobs", "Hostile mobs too", false))
}

/// The velocity toward `to` from `from`, each axis capped (the horizontal speed split between x
/// and z by their share of the distance).
pub fn toward(from: [f64; 3], to: [f64; 3], horizontal: f64, vertical: f64) -> [f64; 3] {
    let (dx, dy, dz) = (to[0] - from[0], to[1] - from[1], to[2] - from[2]);
    let flat = (dx * dx + dz * dz).sqrt();
    let (vx, vz) = if flat < 1e-5 {
        (0.0, 0.0)
    } else {
        let s = flat.min(horizontal) / flat;
        (dx * s, dz * s)
    };
    let vy = dy.clamp(-vertical, vertical);
    [vx, vy, vz]
}

#[cfg(test)]
mod tests {
    #[test]
    fn capped() {
        let v = super::toward([0.0; 3], [30.0, 10.0, 40.0], 2.0, 1.0);
        assert!(((v[0] * v[0] + v[2] * v[2]).sqrt() - 2.0).abs() < 1e-9);
        assert_eq!(v[1], 1.0);
        assert_eq!(super::toward([0.0; 3], [0.5, -0.2, 0.0], 2.0, 1.0), [0.5, -0.2, 0.0]);
    }
}
