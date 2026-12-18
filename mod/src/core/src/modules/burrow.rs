//! Burrow: you jump and a block is put into the cell you stood in, so you end up inside it; a
//! rubberband then moves you up (block to use, automatic, trigger height, rubberband height, only
//! in holes, centre; no packet-jump "instant" mode or timer: Horizon's server takes one move a
//! tick).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "burrow";
pub const BLOCKS: &[&str] = &["obsidian", "ender_chest", "anvil", "held"];

pub fn info() -> Info {
    Info::new(ID, "Burrow", Category::Combat, "Puts a block into your own cell as you jump, clipping you into it.")
        .setting(Setting::choice("block", "Block", BLOCKS, "obsidian"))
        .setting(Setting::bool("automatic", "Automatic", true).help("Jumps by itself; off waits for your jump."))
        .setting(
            Setting::float("trigger", "Trigger height", 1.15, 0.5, 1.25, 0.05)
                .unit(" blocks")
                .help("How high you must be before the block goes in."),
        )
        .setting(Setting::float("rubberband", "Rubberband height", 12.0, 1.0, 20.0, 0.5).unit(" blocks"))
        .setting(Setting::bool("only_in_holes", "Only in holes", false))
        .setting(Setting::bool("center", "Centre", true).help("Moves you to the middle of the block first."))
}

/// Whether an item is one the choice allows (`held` allows whatever is held, checked by the caller).
pub fn fits(block: &str, item: &str) -> bool {
    let short = item.strip_prefix("minecraft:").unwrap_or(item);
    match block {
        "obsidian" => matches!(short, "obsidian" | "crying_obsidian"),
        "ender_chest" => short == "ender_chest",
        "anvil" => matches!(short, "anvil" | "chipped_anvil" | "damaged_anvil"),
        _ => true,
    }
}

/// A burrow under way: the cell, and for how many ticks the player has been over the trigger
/// height (the server refuses a block inside the player as it last saw them, so the block waits
/// until a move above the cell has gone out).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Run {
    pub cell: [i32; 3],
    pub high: u8,
}

impl Run {
    /// A tick at height `y`: whether the block may go now.
    pub fn tick(&mut self, y: f64, trigger: f64) -> bool {
        if triggered(y, self.cell[1], trigger) {
            self.high = self.high.saturating_add(1);
        } else {
            self.high = 0;
        }
        self.high >= 3
    }
}

/// Whether the player is high enough over the cell's floor to place.
pub fn triggered(player_y: f64, cell_y: i32, trigger: f64) -> bool {
    player_y > f64::from(cell_y) + trigger
}

#[cfg(test)]
mod tests {
    #[test]
    fn blocks_by_choice() {
        assert!(super::fits("obsidian", "minecraft:crying_obsidian"));
        assert!(!super::fits("obsidian", "minecraft:stone"));
        assert!(super::fits("anvil", "minecraft:chipped_anvil"));
        assert!(super::fits("held", "minecraft:dirt"));
    }

    #[test]
    fn waits_a_tick_above_the_cell() {
        let mut r = super::Run { cell: [0, 64, 0], high: 0 };
        let ys = [64.42, 65.17, 65.25, 65.17, 65.0];
        let go: Vec<bool> = ys.iter().map(|&y| r.tick(y, 1.1)).collect();
        assert_eq!(go, [false, false, false, true, false]);
    }

    #[test]
    fn triggers_above_the_cell() {
        assert!(!super::triggered(64.5, 64, 1.1));
        assert!(super::triggered(65.2, 64, 1.1));
    }
}
