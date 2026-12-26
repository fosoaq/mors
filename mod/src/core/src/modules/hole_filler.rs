//! Hole Filler: fills the one-block holes around you (or near enemies) so nobody hides in them
//! (blocks, range, doubles, only near targets with a range, ignore safe holes, delay, blocks per
//! tick, rotate, swing).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "hole_filler";

pub fn info() -> Info {
    Info::new(ID, "Hole Filler", Category::Combat, "Fills the holes around you so enemies can't hide in them.")
        .setting(
            Setting::list(
                "blocks",
                "Blocks",
                &["minecraft:obsidian", "minecraft:crying_obsidian", "minecraft:cobweb", "minecraft:cobblestone"],
            )
            .of(crate::setting::Ids::Blocks),
        )
        .setting(Setting::float("range", "Range", 4.5, 1.0, 6.0, 0.5).unit("blocks"))
        .setting(Setting::bool("near_targets", "Only near players", true))
        .setting(
            Setting::float("target_range", "Player range", 3.0, 1.0, 8.0, 0.5)
                .unit("blocks")
                .shown_when("near_targets", &["on"]),
        )
        .setting(Setting::bool("own", "Not my own", true).help("Leaves the hole you stand in or next to alone."))
        .setting(Setting::int("delay", "Delay", 1, 0, 20).unit("ticks"))
        .setting(Setting::int("per_tick", "Blocks per tick", 2, 1, 8))
        .setting(Setting::bool("swing", "Swing", true))
}

/// Whether `p` is a hole: open with room for a player, walled on four sides and below.
pub fn hole(open: impl Fn([i32; 3]) -> bool, solid: impl Fn([i32; 3]) -> bool, p: [i32; 3]) -> bool {
    let [x, y, z] = p;
    open(p)
        && open([x, y + 1, z])
        && open([x, y + 2, z])
        && solid([x, y - 1, z])
        && [[x + 1, y, z], [x - 1, y, z], [x, y, z + 1], [x, y, z - 1]].iter().all(|&q| solid(q))
}

#[derive(Default)]
pub struct State {
    pub wait: u32,
}

#[cfg(test)]
mod tests {
    #[test]
    fn holes() {
        let open = |p: [i32; 3]| p == [0, 64, 0] || p[1] > 64;
        let solid = |p: [i32; 3]| !(p == [0, 64, 0] || p[1] > 64);
        assert!(super::hole(open, solid, [0, 64, 0]));
        assert!(!super::hole(open, solid, [1, 64, 0]));
    }
}
