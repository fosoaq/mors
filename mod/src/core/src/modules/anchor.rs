//! Anchor: over a hole (a 1×1 pit walled on four sides), you are pulled into its middle and down
//! it (max height, min pitch, cancel jump in hole, pull, pull speed).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "anchor";

pub fn info() -> Info {
    Info::new(ID, "Anchor", Category::Movement, "Pulls you into holes you pass over.")
        .setting(Setting::int("max_height", "Max height", 10, 1, 30).unit("blocks"))
        .setting(
            Setting::float("min_pitch", "Min pitch", 0.0, -90.0, 90.0, 5.0)
                .unit("°")
                .help("Only while looking at least this far down."),
        )
        .setting(Setting::bool("cancel_jump", "No jumping in a hole", false))
        .setting(Setting::bool("pull", "Pull down", true))
        .setting(Setting::float("pull_speed", "Pull speed", 0.3, 0.05, 2.0, 0.05).shown_when("pull", &["on"]))
}

/// The horizontal speed that centres a player at `(x, z)` over the block column `(bx, bz)`
/// within a tick (capped so it never overshoots).
pub fn centre(x: f64, z: f64, bx: i32, bz: i32) -> [f64; 2] {
    let dx = f64::from(bx) + 0.5 - x;
    let dz = f64::from(bz) + 0.5 - z;
    [dx.clamp(-0.2, 0.2), dz.clamp(-0.2, 0.2)]
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_pull_points_at_the_middle() {
        assert_eq!(super::centre(10.4, -3.6, 10, -4), [0.09999999999999964, 0.10000000000000009]);
        assert_eq!(super::centre(13.0, 0.5, 10, 0), [-0.2, 0.0]);
    }
}
