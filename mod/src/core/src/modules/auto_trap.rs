//! Auto Trap: boxes the nearest player in obsidian (blocks, range, target priority, top / bottom
//! placement: full, top, face, none; blocks per tick, delay, rotate, swing, self toggle).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_trap";
pub const TOP: &[&str] = &["full", "top", "none"];
pub const BOTTOM: &[&str] = &["full", "single", "none"];

pub fn info() -> Info {
    Info::new(ID, "Auto Trap", Category::Combat, "Traps the nearest player in obsidian.")
        .setting(
            Setting::list(
                "blocks",
                "Blocks",
                &["minecraft:obsidian", "minecraft:crying_obsidian", "minecraft:cobblestone"],
            )
            .of(crate::setting::Ids::Blocks),
        )
        .setting(Setting::float("range", "Range", 4.5, 1.0, 6.0, 0.5).unit("blocks"))
        .setting(
            Setting::choice("top", "Top", TOP, "full").help("Full: the head ring and the roof. Top: only the roof."),
        )
        .setting(
            Setting::choice("bottom", "Bottom", BOTTOM, "single")
                .help("Full: the feet ring and below. Single: below only."),
        )
        .setting(Setting::int("per_tick", "Blocks per tick", 2, 1, 8))
        .setting(Setting::int("delay", "Delay", 1, 0, 20).unit("ticks"))
        .setting(Setting::bool("friends", "Skip friends", true))
        .setting(Setting::bool("swing", "Swing", true))
}

/// The blocks of the trap around a player standing in `feet`.
pub fn shape(feet: [i32; 3], top: &str, bottom: &str) -> Vec<[i32; 3]> {
    let [x, y, z] = feet;
    let ring = |y: i32| [[x + 1, y, z], [x - 1, y, z], [x, y, z + 1], [x, y, z - 1]];
    let mut out = Vec::new();
    match bottom {
        "full" => {
            out.push([x, y - 1, z]);
            out.extend(ring(y));
        }
        "single" => out.push([x, y - 1, z]),
        _ => {}
    }
    match top {
        "full" => {
            out.extend(ring(y + 1));
            // The roof needs something to rest on: one block over the ring first.
            out.push([x + 1, y + 2, z]);
            out.push([x, y + 2, z]);
        }
        "top" => out.push([x, y + 2, z]),
        _ => {}
    }
    out
}

#[derive(Default)]
pub struct State {
    pub wait: u32,
}

#[cfg(test)]
mod tests {
    #[test]
    fn trap() {
        assert_eq!(super::shape([0, 64, 0], "full", "full").len(), 11);
        assert_eq!(super::shape([0, 64, 0], "top", "none"), vec![[0, 66, 0]]);
    }
}
