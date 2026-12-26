//! Spawn Proofer: covers the blocks mobs could spawn on (blocks list, range, delay, per tick).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "spawn_proofer";

pub fn info() -> Info {
    Info::new(ID, "Spawn Proofer", Category::World, "Covers the floor around you so mobs can't spawn.")
        .setting(
            Setting::list(
                "blocks",
                "Blocks",
                &[
                    "minecraft:stone_button",
                    "minecraft:oak_button",
                    "minecraft:stone_pressure_plate",
                    "minecraft:oak_slab",
                    "minecraft:torch",
                ],
            )
            .of(crate::setting::Ids::Blocks),
        )
        .setting(Setting::float("range", "Range", 4.5, 1.0, 6.0, 0.5).unit("blocks"))
        .setting(Setting::int("per_tick", "Blocks per tick", 1, 1, 8))
        .setting(Setting::int("delay", "Delay", 2, 0, 20).unit("ticks"))
}

#[derive(Default)]
pub struct State {
    pub wait: u32,
}
