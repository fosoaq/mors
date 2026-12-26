//! Anti Anvil: an anvil falling at you meets a block placed over your head first (blocks, swing).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "anti_anvil";

pub fn info() -> Info {
    Info::new(ID, "Anti Anvil", Category::Combat, "Blocks anvils falling on your head.").setting(
        Setting::list(
            "blocks",
            "Blocks",
            &["obsidian", "crying_obsidian", "cobblestone", "stone", "netherrack", "dirt"],
        )
        .of(crate::setting::Ids::Blocks),
    )
}
