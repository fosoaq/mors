//! Surround: obsidian around your feet against crystals (blocks, center, only on ground, toggle on
//! Y change, toggle on complete, place below, blocks per tick, rotate, swing).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "surround";

pub fn info() -> Info {
    Info::new(ID, "Surround", Category::Combat, "Surrounds your feet with obsidian.")
        .setting(
            Setting::list(
                "blocks",
                "Blocks",
                &[
                    "minecraft:obsidian",
                    "minecraft:crying_obsidian",
                    "minecraft:netherite_block",
                    "minecraft:ender_chest",
                    "minecraft:respawn_anchor",
                ],
            )
            .of(crate::setting::Ids::Blocks),
        )
        .setting(Setting::int("per_tick", "Blocks per tick", 2, 1, 8))
        .setting(Setting::bool("below", "Place below", true).help("Also the block under you, if missing."))
        .setting(Setting::bool("double", "Double height", false).help("A second ring at head height."))
        .setting(Setting::bool("only_ground", "Only on ground", true))
        .setting(Setting::bool("toggle_y", "Off on Y change", true).help("Turns off when you go up or down."))
        .setting(Setting::bool("toggle_done", "Off when done", false))
        .setting(Setting::bool("air_place", "Air place", true))
        .setting(Setting::bool("swing", "Swing", true))
}

/// The positions of the ring around `feet` (with the block below, and a head ring, if asked).
pub fn ring(feet: [i32; 3], below: bool, double: bool) -> Vec<[i32; 3]> {
    let [x, y, z] = feet;
    let mut out = Vec::new();
    if below {
        out.push([x, y - 1, z]);
    }
    for dy in 0..=i32::from(double) {
        out.extend([[x + 1, y + dy, z], [x - 1, y + dy, z], [x, y + dy, z + 1], [x, y + dy, z - 1]]);
    }
    out
}

#[derive(Default)]
pub struct State {
    /// The feet's height when it was turned on.
    pub y: Option<i32>,
}

#[cfg(test)]
mod tests {
    #[test]
    fn ring() {
        assert_eq!(super::ring([0, 64, 0], true, false).len(), 5);
        assert_eq!(super::ring([0, 64, 0], false, true).len(), 8);
    }
}
