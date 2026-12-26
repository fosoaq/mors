//! Block Walk: the listed blocks (cobwebs and snow layers at first) collide like a full block,
//! so you walk on top of them.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "block_walk";

pub fn info() -> Info {
    Info::new(ID, "Block Walk", Category::Movement, "Walks on top of cobwebs, snow and other listed blocks.").setting(
        Setting::list("blocks", "Blocks", &["cobweb", "snow"])
            .of(crate::setting::Ids::Blocks)
            .help("Block ids that become a full block for you."),
    )
}
