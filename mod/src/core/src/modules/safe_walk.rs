//! Safe Walk: never walks off an edge (minimum fall distance, edge distance, sneak at the edge,
//! also when sprinting, in the air too). The game's own sneak edge-holding does the stopping: the
//! module sneaks just before the edge would drop the player.

use crate::{
    module::{Category, Info},
    moves::Footprint,
    setting::Setting,
};

pub const ID: &str = "safe_walk";

pub fn info() -> Info {
    Info::new(ID, "Safe Walk", Category::Movement, "Stops you at edges, as sneaking does.")
        .setting(
            Setting::int("fall", "Minimum fall", 2, 1, 30)
                .unit("blocks")
                .help("Edges with less of a drop are walked off."),
        )
        .setting(Setting::float("edge", "Edge distance", 0.0, 0.0, 0.3, 0.01).help("How far before the edge it stops."))
        .setting(Setting::bool("sprinting", "While sprinting", true).help("Also stops a sprint at the edge."))
}

/// Whether the player standing on `feet_y` with `foot` (already moved by this tick's velocity)
/// would fall at least `fall` blocks. `solid(x, y, z)` says whether a block column cell holds
/// the player (any collision box at or below its top).
pub fn drops(foot: Footprint, feet_y: f64, edge: f64, fall: i32, solid: impl Fn(i32, i32, i32) -> bool) -> bool {
    let foot = foot.shrunk(edge);
    let top = (feet_y - 1e-3).floor() as i32;
    !foot.columns().any(|(x, z)| (0..fall.max(1)).any(|d| solid(x, top - d, z)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_and_depth() {
        // Ground is x <= 0 at y 63, the player stands on y 64.
        let ground = |x: i32, y: i32, _z: i32| x <= 0 && y == 63;
        assert!(!drops(Footprint::around(0.5, 0.5, 0.3), 64.0, 0.0, 2, ground));
        assert!(!drops(Footprint::around(1.2, 0.5, 0.3), 64.0, 0.0, 2, ground), "still half on it");
        assert!(drops(Footprint::around(1.4, 0.5, 0.3), 64.0, 0.0, 2, ground));
        assert!(drops(Footprint::around(1.2, 0.5, 0.3), 64.0, 0.25, 2, ground), "stops sooner with an edge distance");
        // A one-block step down is walked off with minimum fall 2.
        let step = |x: i32, y: i32, _z: i32| (x <= 0 && y == 63) || y == 62;
        assert!(!drops(Footprint::around(1.5, 0.5, 0.3), 64.0, 0.0, 2, step));
        assert!(drops(Footprint::around(1.5, 0.5, 0.3), 64.0, 0.0, 1, step));
    }
}
