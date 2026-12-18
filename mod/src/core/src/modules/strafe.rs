//! Strafe: full control in the air: the speed you have turns at once to where the keys point.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "strafe";

pub fn info() -> Info {
    Info::new(ID, "Strafe", Category::Movement, "Lets you change direction in mid air.").setting(Setting::bool(
        "ground",
        "On the ground too",
        false,
    ))
}

/// The horizontal speed turned toward `dir` (a unit heading), keeping its size.
pub fn turn(v: (f64, f64), dir: (f64, f64)) -> (f64, f64) {
    let speed = (v.0 * v.0 + v.1 * v.1).sqrt();
    (dir.0 * speed, dir.1 * speed)
}

#[cfg(test)]
mod tests {
    #[test]
    fn keeps_speed() {
        let (x, z) = super::turn((0.3, 0.4), (1.0, 0.0));
        assert!((x - 0.5).abs() < 1e-9 && z.abs() < 1e-9);
    }
}
