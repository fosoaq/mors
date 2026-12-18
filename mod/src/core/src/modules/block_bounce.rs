//! Block Bounce: a jump off slime, a bed or honey goes higher (the motion added).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "block_bounce";

pub fn info() -> Info {
    Info::new(ID, "Block Bounce", Category::Movement, "Jumps higher off slime, beds and honey.")
        .setting(Setting::float("motion", "Motion", 0.42, 0.2, 2.0, 0.02))
}

/// Blocks a jump bounces off.
pub fn bouncy(name: &str) -> bool {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    n == "slime_block" || n == "honey_block" || n.ends_with("_bed")
}
