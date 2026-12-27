//! Sound Blocker: mutes the sounds you name (sounds list, volume options).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "sound_blocker";

pub fn info() -> Info {
    Info::new(ID, "Sound Blocker", Category::Render, "Mutes the sounds you name.").setting(
        Setting::list(
            "sounds",
            "Sounds",
            &["entity.generic.explode", "entity.wither.spawn", "entity.ender_dragon.death"],
        )
        .of(crate::setting::Ids::Sounds)
        .help("Sound ids or parts of them (block.anvil, ambient.cave…)."),
    )
}

/// Whether a sound id is muted by the list (any entry contained in it).
pub fn muted(list: &[String], id: &str) -> bool {
    let id = id.strip_prefix("minecraft:").unwrap_or(id);
    list.iter()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .any(|l| id.contains(l.strip_prefix("minecraft:").unwrap_or(l)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn mutes() {
        assert!(super::muted(&["block.anvil".into()], "minecraft:block.anvil.land"));
        assert!(!super::muted(&["block.anvil".into()], "minecraft:block.stone.break"));
    }
}
