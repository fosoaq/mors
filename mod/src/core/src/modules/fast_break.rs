//! Fast Break: digs faster (break damage: the block breaks once the dig is this far along; only
//! with a tool; no break delay: the game's 5 ticks between blocks). The server checks the dig's
//! time itself: below about 0.7 it refuses the break.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "fast_break";

pub fn info() -> Info {
    Info::new(ID, "Fast Break", Category::World, "Breaks blocks sooner and without the wait between them.")
        .setting(
            Setting::float("break_at", "Break at", 0.8, 0.5, 1.0, 0.05)
                .help("How far along the dig ends (1 = the game's). Servers refuse much below 0.7."),
        )
        .setting(Setting::bool("no_delay", "No break delay", true).help("No 5-tick wait before the next block."))
        .setting(Setting::bool("only_tool", "Only with a tool", false))
}

/// A digging tool.
pub fn tool(item: &str) -> bool {
    item.ends_with("_pickaxe")
        || item.ends_with("_axe")
        || item.ends_with("_shovel")
        || item.ends_with("_hoe")
        || item == "minecraft:shears"
}

/// The dig's progress after Fast Break: done (1) once it is past `break_at`.
pub fn progress(done: f32, break_at: f64) -> f32 {
    if done < 1.0 && f64::from(done) >= break_at { 1.0 } else { done }
}

#[cfg(test)]
mod tests {
    #[test]
    fn breaks_early() {
        assert_eq!(super::progress(0.85, 0.8), 1.0);
        assert_eq!(super::progress(0.5, 0.8), 0.5);
        assert!(super::tool("minecraft:diamond_pickaxe") && !super::tool("minecraft:stick"));
    }
}
