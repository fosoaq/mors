//! Auto Armor: wears the best armor it carries (preferred protection, swap delay, avoided
//! enchantments, blast protection leggings, anti break, ignore elytra, only with the inventory
//! open).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_armor";
pub const PROTECTION: &[&str] = &["protection", "blast_protection", "fire_protection", "projectile_protection"];

pub fn info() -> Info {
    Info::new(ID, "Auto Armor", Category::Combat, "Puts on the best armor you carry.")
        .setting(Setting::choice("prefer", "Preferred protection", PROTECTION, "protection"))
        .setting(Setting::int("delay", "Delay", 2, 0, 20).unit("ticks").help("Between two pieces."))
        .setting(
            Setting::bool("blast_leggings", "Blast protection leggings", true)
                .help("Leggings prefer blast protection."),
        )
        .setting(
            Setting::bool("avoid_curses", "Avoid binding curse", true)
                .help("Never puts on a piece with Curse of Binding."),
        )
        .setting(
            Setting::bool("ignore_elytra", "Keep the elytra", true).help("Never swaps a worn elytra for a chestplate."),
        )
        .setting(Setting::bool("anti_break", "Anti break", false).help("Takes off pieces about to break."))
        .setting(
            Setting::bool("inventory_only", "Only in the inventory", false)
                .help("Only while the inventory screen is open."),
        )
}

/// The armor slot (0 head … 3 feet) an item goes on.
pub fn slot_of(item: &str) -> Option<usize> {
    let i = item.strip_prefix("minecraft:").unwrap_or(item);
    if i.ends_with("_helmet") || i == "turtle_helmet" {
        Some(0)
    } else if i.ends_with("_chestplate") || i == "elytra" {
        Some(1)
    } else if i.ends_with("_leggings") {
        Some(2)
    } else if i.ends_with("_boots") {
        Some(3)
    } else {
        None
    }
}

/// A piece as Auto Armor weighs it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Piece {
    pub item: String,
    /// Protection-like enchantment levels by id (`protection`, `blast_protection`…, `unbreaking`, `mending`).
    pub enchants: Vec<(String, u32)>,
    pub binding: bool,
    /// Durability left as a share (1 for a new one).
    pub left: f32,
}

fn level(p: &Piece, id: &str) -> u32 {
    p.enchants.iter().find(|(e, _)| e == id || e.strip_prefix("minecraft:") == Some(id)).map_or(0, |(_, l)| *l)
}

/// The material's armor points (as the game's on the chest) in tenths, roughly by tier.
fn tier(item: &str) -> u32 {
    let i = item.strip_prefix("minecraft:").unwrap_or(item);
    if i.starts_with("netherite_") {
        60
    } else if i.starts_with("diamond_") {
        50
    } else if i.starts_with("iron_") || i == "turtle_helmet" {
        40
    } else if i.starts_with("chainmail_") {
        30
    } else if i.starts_with("golden_") || i.starts_with("copper_") {
        20
    } else if i.starts_with("leather_") {
        10
    } else {
        0
    }
}

/// How good a piece is in armor slot `slot`; `None` when it may not be worn by these options.
pub fn score(
    p: &Piece,
    slot: usize,
    prefer: &str,
    blast_leggings: bool,
    avoid_curses: bool,
    anti_break: bool,
) -> Option<u32> {
    if avoid_curses && p.binding {
        return None;
    }
    if anti_break && p.left < 0.05 {
        return None;
    }
    let prefer = if slot == 2 && blast_leggings { "blast_protection" } else { prefer };
    Some(
        tier(&p.item) * 100
            + level(p, prefer) * 30
            + level(p, "protection") * 20
            + (level(p, "blast_protection") + level(p, "fire_protection") + level(p, "projectile_protection")) * 5
            + level(p, "unbreaking") * 2
            + level(p, "mending") * 3,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(item: &str, enchants: &[(&str, u32)]) -> Piece {
        Piece {
            item: item.into(),
            enchants: enchants.iter().map(|(e, l)| ((*e).into(), *l)).collect(),
            binding: false,
            left: 1.0,
        }
    }

    #[test]
    fn slots_and_scores() {
        assert_eq!(slot_of("minecraft:diamond_helmet"), Some(0));
        assert_eq!(slot_of("minecraft:elytra"), Some(1));
        assert_eq!(slot_of("minecraft:iron_boots"), Some(3));
        assert_eq!(slot_of("minecraft:stick"), None);
        let s = |p: &Piece, slot| score(p, slot, "protection", true, true, false).unwrap();
        assert!(
            s(&piece("minecraft:diamond_chestplate", &[]), 1)
                > s(&piece("minecraft:iron_chestplate", &[("protection", 4)]), 1)
        );
        assert!(
            s(&piece("minecraft:iron_chestplate", &[("protection", 4)]), 1)
                > s(&piece("minecraft:iron_chestplate", &[]), 1)
        );
        assert!(
            s(&piece("minecraft:diamond_leggings", &[("blast_protection", 4)]), 2)
                > s(&piece("minecraft:diamond_leggings", &[("protection", 4)]), 2)
        );
        let mut cursed = piece("minecraft:netherite_helmet", &[]);
        cursed.binding = true;
        assert_eq!(score(&cursed, 0, "protection", true, true, false), None);
    }
}
