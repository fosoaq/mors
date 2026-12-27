//! Self Trap: boxes yourself in (blocks, top / bottom placement, blocks per tick, turn off when
//! done).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "self_trap";

pub fn info() -> Info {
    Info::new(ID, "Self Trap", Category::Combat, "Boxes you in with obsidian.")
        .setting(
            Setting::list(
                "blocks",
                "Blocks",
                &["minecraft:obsidian", "minecraft:crying_obsidian", "minecraft:cobblestone"],
            )
            .of(crate::setting::Ids::Blocks),
        )
        .setting(Setting::choice("top", "Top", crate::modules::auto_trap::TOP, "full"))
        .setting(Setting::choice("bottom", "Bottom", crate::modules::auto_trap::BOTTOM, "full"))
        .setting(Setting::int("per_tick", "Blocks per tick", 2, 1, 8))
        .setting(Setting::bool("toggle_done", "Off when done", true))
        .setting(Setting::bool("swing", "Swing", true))
}
