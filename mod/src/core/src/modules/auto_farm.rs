//! Auto Farm: harvests grown crops around the player, plants them again and bone-meals the young
//! ones (crops list, fully grown only, replant, plant bare farmland, bone meal, prefer Fortune,
//! switch back, range, interact delay, use delay). Column crops (sugar cane, cactus, bamboo) keep
//! their bottom block.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_farm";
pub const CROPS: &[&str] = &[
    "minecraft:wheat",
    "minecraft:carrots",
    "minecraft:potatoes",
    "minecraft:beetroots",
    "minecraft:nether_wart",
    "minecraft:cocoa",
    "minecraft:sweet_berry_bush",
    "minecraft:pumpkin",
    "minecraft:melon",
    "minecraft:sugar_cane",
    "minecraft:cactus",
    "minecraft:bamboo",
];

pub fn info() -> Info {
    Info::new(ID, "Auto Farm", Category::World, "Harvests grown crops around you and plants them again.")
        .setting(Setting::float("range", "Range", 4.5, 1.0, 6.0, 0.5).unit("blocks"))
        .setting(Setting::list("crops", "Crops", CROPS).of(crate::setting::Ids::Blocks).help("Crop blocks to farm."))
        .setting(Setting::bool("grown_only", "Fully grown only", true))
        .setting(Setting::bool("replant", "Replant", true).help("Plants the seed again where a crop was harvested."))
        .setting(Setting::bool("plant", "Plant bare farmland", false))
        .setting(
            Setting::bool("bonemeal", "Bone meal", false).help("Grows young crops with bone meal from the hotbar."),
        )
        .setting(Setting::bool("fortune", "Prefer Fortune", true).help("Harvests with a Fortune tool from the hotbar."))
        .setting(Setting::int("delay", "Delay", 2, 0, 20).unit("ticks").help("Between actions."))
        .setting(Setting::int("per_tick", "Max per tick", 2, 1, 8).help("Harvests a tick."))
        .setting(Setting::bool("switch_back", "Switch back", true).help("The slot held before comes back when done."))
        .setting(Setting::bool("swing", "Swing", true))
}

/// What to do with a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Break it (left click).
    Harvest,
    /// Pick it with a right click (sweet berries).
    Pick,
    /// Bone-meal it.
    Grow,
}

/// The age at which a crop is grown.
pub fn grown_age(block: &str) -> Option<u32> {
    Some(match block {
        "minecraft:wheat" | "minecraft:carrots" | "minecraft:potatoes" => 7,
        "minecraft:beetroots" | "minecraft:nether_wart" | "minecraft:sweet_berry_bush" => 3,
        "minecraft:cocoa" => 2,
        _ => return None,
    })
}

/// A column crop: only the blocks above the bottom one are cut.
pub fn column(block: &str) -> bool {
    matches!(block, "minecraft:sugar_cane" | "minecraft:cactus" | "minecraft:bamboo")
}

/// The seed item for a crop (what Replant puts back).
pub fn seed(block: &str) -> Option<&'static str> {
    Some(match block {
        "minecraft:wheat" => "minecraft:wheat_seeds",
        "minecraft:carrots" => "minecraft:carrot",
        "minecraft:potatoes" => "minecraft:potato",
        "minecraft:beetroots" => "minecraft:beetroot_seeds",
        "minecraft:nether_wart" => "minecraft:nether_wart",
        _ => return None,
    })
}

/// The ground a seed is planted on.
pub fn soil(seed: &str) -> &'static str {
    if seed == "minecraft:nether_wart" { "minecraft:soul_sand" } else { "minecraft:farmland" }
}

/// Whether `block` is in the crops list (ids with or without `minecraft:`).
pub fn wanted(crops: &[String], block: &str) -> bool {
    let short = block.strip_prefix("minecraft:").unwrap_or(block);
    crops.iter().any(|c| {
        let c = c.trim();
        c == block || c.strip_prefix("minecraft:").unwrap_or(c) == short
    })
}

/// What to do with `block` (its `age`, the block `below`), if anything.
pub fn act(block: &str, age: Option<u32>, below: &str, grown_only: bool, bonemeal: bool) -> Option<Act> {
    if column(block) {
        return (below == block).then_some(Act::Harvest);
    }
    if matches!(block, "minecraft:pumpkin" | "minecraft:melon") {
        return Some(Act::Harvest);
    }
    let full = grown_age(block)?;
    let grown = age.unwrap_or(0) >= full;
    if grown || !grown_only {
        return Some(if block == "minecraft:sweet_berry_bush" {
            if age.unwrap_or(0) >= 2 { Act::Pick } else { return None }
        } else {
            Act::Harvest
        });
    }
    // Nether wart takes no bone meal.
    (bonemeal && block != "minecraft:nether_wart").then_some(Act::Grow)
}

/// What Auto Farm remembers between ticks.
#[derive(Default)]
pub struct State {
    pub wait: u32,
    /// Harvested crops to plant again: the soil block and the seed, with ticks left to try.
    pub replant: Vec<([i32; 3], &'static str, u32)>,
    pub switched_from: Option<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acts() {
        assert_eq!(act("minecraft:wheat", Some(7), "minecraft:farmland", true, false), Some(Act::Harvest));
        assert_eq!(act("minecraft:wheat", Some(3), "minecraft:farmland", true, false), None);
        assert_eq!(act("minecraft:wheat", Some(3), "minecraft:farmland", true, true), Some(Act::Grow));
        assert_eq!(act("minecraft:nether_wart", Some(1), "minecraft:soul_sand", true, true), None);
        assert_eq!(act("minecraft:sugar_cane", None, "minecraft:sugar_cane", true, false), Some(Act::Harvest));
        assert_eq!(act("minecraft:sugar_cane", None, "minecraft:sand", true, false), None);
        assert_eq!(act("minecraft:sweet_berry_bush", Some(3), "minecraft:grass_block", true, false), Some(Act::Pick));
        assert_eq!(seed("minecraft:carrots"), Some("minecraft:carrot"));
        assert!(wanted(&["wheat".into()], "minecraft:wheat"));
    }
}
