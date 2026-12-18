//! Stash Finder: chunks holding many storage blocks (a stash) are reported once, with their
//! coordinates, and written to `stashes.txt` (storage blocks, minimum count, minimum distance,
//! notifications).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "stash_finder";
pub const STORAGE: &[&str] =
    &["chest", "trapped_chest", "barrel", "shulker_box", "ender_chest", "hopper", "dispenser", "dropper", "furnace"];

pub fn info() -> Info {
    Info::new(ID, "Stash Finder", Category::World, "Reports chunks full of chests, barrels and shulkers.")
        .setting(Setting::multi(
            "blocks",
            "Storage blocks",
            STORAGE,
            &["chest", "trapped_chest", "barrel", "shulker_box"],
        ))
        .setting(Setting::int("min", "Minimum count", 6, 1, 100))
        .setting(
            Setting::int("distance", "Minimum distance", 0, 0, 100000)
                .step(100.0)
                .unit("blocks")
                .help("From 0 0: stashes near spawn are skipped."),
        )
}

/// The storage kind a block id counts as (`shulker_box` for every coloured one).
pub fn kind(block: &str) -> Option<&'static str> {
    let path = block.strip_prefix("minecraft:")?;
    if path.ends_with("shulker_box") {
        return Some("shulker_box");
    }
    STORAGE.iter().copied().find(|k| *k == path)
}

#[derive(Default)]
pub struct State {
    /// Chunks already reported, per dimension.
    pub found: Vec<(String, i32, i32)>,
}

#[cfg(test)]
mod tests {
    #[test]
    fn kinds() {
        assert_eq!(super::kind("minecraft:red_shulker_box"), Some("shulker_box"));
        assert_eq!(super::kind("minecraft:barrel"), Some("barrel"));
        assert_eq!(super::kind("minecraft:stone"), None);
    }
}
