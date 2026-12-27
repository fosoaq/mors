//! Collisions: listed blocks get a full collision box, the air over magma blocks too (unless
//! sneaking), and the world border can be walked through ("unloaded chunks" left out: Horizon
//! keeps the player out of chunks it hasn't got).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "collisions";

pub fn info() -> Info {
    Info::new(ID, "Collisions", Category::World, "Adds collision boxes to blocks you choose and over magma.")
        .setting(
            Setting::list("blocks", "Blocks", &[])
                .of(crate::setting::Ids::Blocks)
                .help("Block ids that become a full block for you."),
        )
        .setting(
            Setting::bool("magma", "Magma", false).help("Keeps you from stepping on magma blocks (sneak to step on)."),
        )
        .setting(
            Setting::bool("ignore_border", "Ignore border", false)
                .help("Walks through the world border (a server may set you back)."),
        )
}
