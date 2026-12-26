//! Liquid Filler: fills the liquid source blocks around you (liquids, range, blocks per tick,
//! delay, blocks list).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "liquid_filler";
pub const LIQUIDS: &[&str] = &["water", "lava"];

pub fn info() -> Info {
    Info::new(ID, "Liquid Filler", Category::World, "Fills the water and lava sources around you.")
        .setting(Setting::multi("liquids", "Liquids", LIQUIDS, &["lava"]))
        .setting(
            Setting::list(
                "blocks",
                "Blocks",
                &["minecraft:cobblestone", "minecraft:netherrack", "minecraft:dirt", "minecraft:stone"],
            )
            .of(crate::setting::Ids::Blocks),
        )
        .setting(Setting::float("range", "Range", 4.5, 1.0, 6.0, 0.5).unit("blocks"))
        .setting(Setting::int("per_tick", "Blocks per tick", 1, 1, 8))
        .setting(Setting::int("delay", "Delay", 1, 0, 20).unit("ticks"))
}

#[derive(Default)]
pub struct State {
    pub wait: u32,
}
