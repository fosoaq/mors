//! No Mining Trace: your crosshair goes through mobs and players to the block behind, so you
//! keep mining past them (only with a pickaxe, entities still targeted).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "no_mining_trace";

pub fn info() -> Info {
    Info::new(ID, "No Mining Trace", Category::Player, "Mines through mobs and players in the way.")
        .setting(Setting::bool("pickaxe", "Only with a pickaxe", true))
        .setting(
            Setting::list("keep", "Still targeted", &[])
                .of(crate::setting::Ids::Mobs)
                .help("Entity ids your crosshair still meets (minecraft:villager…)."),
        )
}

/// Whether the crosshair passes through an entity of `kind` while holding `held`.
pub fn passes(only_pickaxe: bool, keep: &[String], held: Option<&str>, kind: &str) -> bool {
    if only_pickaxe && !held.is_some_and(|h| h.ends_with("_pickaxe")) {
        return false;
    }
    let short = kind.strip_prefix("minecraft:").unwrap_or(kind);
    !keep.iter().map(|k| k.trim()).any(|k| k.strip_prefix("minecraft:").unwrap_or(k) == short)
}

#[cfg(test)]
mod tests {
    #[test]
    fn passes() {
        let keep = vec!["villager".to_string()];
        assert!(super::passes(true, &keep, Some("minecraft:iron_pickaxe"), "minecraft:zombie"));
        assert!(!super::passes(true, &keep, Some("minecraft:iron_pickaxe"), "minecraft:villager"));
        assert!(!super::passes(true, &keep, Some("minecraft:stone"), "minecraft:zombie"));
        assert!(super::passes(false, &keep, None, "minecraft:zombie"));
    }
}
