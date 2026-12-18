//! Elytra Recast: a glide that ended in the air starts again by itself (no second jump press),
//! so a server ending it or a bump doesn't drop you.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "elytra_recast";

pub fn info() -> Info {
    Info::new(ID, "Elytra Recast", Category::Movement, "Opens the elytra again when the glide stops in the air.")
        .setting(Setting::bool("jump", "Only holding jump", false))
        .setting(Setting::int("delay", "Delay", 2, 0, 20).unit("ticks").help("Between tries."))
}
