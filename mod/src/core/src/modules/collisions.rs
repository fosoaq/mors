//! Collisions: listed blocks get a full collision box, the air over magma blocks too (unless
//! sneaking). "Unloaded chunks" and "ignore border" not yet.

use crate::{module::{Category, Info}, setting::Setting};

pub const ID: &str = "collisions";

pub fn info() -> Info {
    Info::new(ID, "Collisions", Category::World, "Adds collision boxes to blocks you choose and over magma.")
        .setting(Setting::list("blocks", "Blocks", &[]).help("Block ids that become a full block for you."))
        .setting(Setting::bool("magma", "Magma", false).help("Keeps you from stepping on magma blocks (sneak to step on)."))
}
