//! Clutch: a long fall ends in water poured from a hotbar bucket just before the ground, then
//! taken back. Only the packet looks down.

use crate::{module::{Category, Info}, setting::Setting};

pub const ID: &str = "clutch";

pub fn info() -> Info {
    Info::new(ID, "Clutch", Category::Movement, "Pours water under a long fall.")
        .setting(Setting::float("min_fall", "Minimum fall", 4.0, 3.0, 64.0, 0.5).unit(" blocks"))
        .setting(Setting::bool("pick_up", "Pick up", true).help("The water goes back into the bucket after landing."))
}

/// The ground is near enough below the feet for the bucket's reach (4.5 from the eyes, 1.62 up),
/// and the fall won't pass it before the next tick's chance.
pub fn pour_now(ground_below: f64, falling_speed: f64) -> bool {
    ground_below <= 2.8 && ground_below > 0.0 && (ground_below <= falling_speed * 1.5 + 0.6 || ground_below <= 1.2)
}

/// The downward speed for the next tick when, at `velocity_y`, it would pass the bucket's reach
/// (2.8 above the ground) and land without a tick inside it: it ends 1.5 above the ground.
pub fn slow_to_reach(ground_below: f64, velocity_y: f64) -> Option<f64> {
    (ground_below > 2.8 && ground_below + velocity_y < 1.2).then(|| -(ground_below - 1.5))
}

#[cfg(test)]
mod tests {
    #[test]
    fn timing() {
        assert!(super::pour_now(1.0, 0.8));
        assert!(!super::pour_now(2.7, 0.3), "wait: the next tick still has room");
        assert!(super::pour_now(2.7, 1.8));
        assert!(!super::pour_now(3.5, 3.0), "out of the bucket's reach");
        assert!(!super::pour_now(0.0, 1.0));
        assert_eq!(super::slow_to_reach(3.7, -3.0), Some(-2.2));
        assert_eq!(super::slow_to_reach(3.7, -1.0), None, "the next tick lands inside the reach");
    }
}
