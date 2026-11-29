//! Ghost Hand: the use button opens a chest, barrel or other container behind the blocks you look
//! at, within reach.
//! Not in the menu yet: in the offscreen test its tick never saw the use press (3 tries, 2026-11-29).

use crate::module::{Category, Info};

pub const ID: &str = "ghost_hand";

pub fn info() -> Info {
    Info::new(ID, "Ghost Hand", Category::Player, "Opens containers through walls.")
}

/// Whether a block id is a container Ghost Hand opens.
pub fn container(block: &str) -> bool {
    let b = block.strip_prefix("minecraft:").unwrap_or(block);
    b.ends_with("chest") || b.ends_with("shulker_box") || b.ends_with("barrel") || matches!(b, "hopper" | "dispenser" | "dropper" | "furnace" | "blast_furnace" | "smoker" | "brewing_stand" | "crafter")
}

#[cfg(test)]
mod tests {
    #[test]
    fn containers() {
        assert!(super::container("minecraft:trapped_chest"));
        assert!(super::container("minecraft:red_shulker_box"));
        assert!(super::container("minecraft:barrel"));
        assert!(!super::container("minecraft:stone"));
    }
}
