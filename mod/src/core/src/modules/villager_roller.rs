//! Villager Roller: a librarian's trades rolled until a wanted enchanted book is offered. The
//! lectern is placed by the villager, its trades looked at, and, with nothing wanted there,
//! broken and placed again; a villager never traded with forgets its offers each time.

use crate::{module::{Category, Info}, setting::Setting};

pub const ID: &str = "villager_roller";

/// The enchantments a librarian can sell, with each one's highest level.
pub const ENCHANTMENTS: &[(&str, u32)] = &[
    ("mending", 1), ("unbreaking", 3), ("efficiency", 5), ("fortune", 3), ("silk_touch", 1),
    ("sharpness", 5), ("smite", 5), ("bane_of_arthropods", 5), ("looting", 3), ("sweeping_edge", 3),
    ("fire_aspect", 2), ("knockback", 2), ("protection", 4), ("fire_protection", 4), ("blast_protection", 4),
    ("projectile_protection", 4), ("feather_falling", 4), ("respiration", 3), ("aqua_affinity", 1), ("depth_strider", 3),
    ("frost_walker", 2), ("thorns", 3), ("power", 5), ("punch", 2), ("flame", 1),
    ("infinity", 1), ("quick_charge", 3), ("multishot", 1), ("piercing", 4), ("loyalty", 3),
    ("riptide", 3), ("channeling", 1), ("impaling", 5), ("luck_of_the_sea", 3), ("lure", 3),
    ("density", 5), ("breach", 4), ("binding_curse", 1), ("vanishing_curse", 1),
];

/// The names as the setting lists them (the same order as `ENCHANTMENTS`).
pub const NAMES: &[&str] = &[
    "mending", "unbreaking", "efficiency", "fortune", "silk_touch", "sharpness", "smite", "bane_of_arthropods", "looting",
    "sweeping_edge", "fire_aspect", "knockback", "protection", "fire_protection", "blast_protection", "projectile_protection",
    "feather_falling", "respiration", "aqua_affinity", "depth_strider", "frost_walker", "thorns", "power", "punch", "flame",
    "infinity", "quick_charge", "multishot", "piercing", "loyalty", "riptide", "channeling", "impaling", "luck_of_the_sea",
    "lure", "density", "breach", "binding_curse", "vanishing_curse",
];

pub fn info() -> Info {
    Info::new(ID, "Villager Roller", Category::World, "Replaces a librarian's lectern until they sell a wanted book.")
        .setting(Setting::multi("wanted", "Enchantments", NAMES, &["mending"]).help("Any one of these stops the rolling."))
        .setting(Setting::bool("max_level", "Highest level only", true).help("Efficiency V, not Efficiency III."))
        .setting(Setting::int("price", "Most emeralds", 64, 1, 64).help("A dearer book is rolled again."))
        .setting(Setting::int("delay", "Delay", 4, 1, 20).unit("ticks"))
}

/// The first of a book's enchantments that is wanted: its name and level. `price` is in emeralds.
pub fn matching<'a>(book: impl IntoIterator<Item = (&'a str, u32)>, wanted: &[&str], max_level: bool, price: u32, most: u32) -> Option<(&'static str, u32)> {
    if price > most {
        return None;
    }
    book.into_iter().find_map(|(id, level)| {
        let short = id.strip_prefix("minecraft:").unwrap_or(id);
        let &(name, max) = ENCHANTMENTS.iter().find(|e| e.0 == short)?;
        (wanted.contains(&name) && (!max_level || level >= max)).then_some((name, level))
    })
}

/// What the rolling remembers between ticks. The rest is read off the world.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The villager's entity id; `None` before the start.
    pub villager: Option<u32>,
    /// Where the lectern goes.
    pub spot: [i32; 3],
    /// The offers seen had nothing wanted: the lectern comes down.
    pub rejected: bool,
    /// The villager was clicked and their window is awaited.
    pub asked: bool,
    /// The dig under way.
    pub dig: Option<([i32; 3], f32)>,
    /// Ticks to the next action.
    pub wait: u32,
    /// Ticks spent waiting on the same thing.
    pub stuck: u32,
    /// Offers looked at so far.
    pub tries: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_table() {
        assert!(NAMES.len() == ENCHANTMENTS.len() && NAMES.iter().zip(ENCHANTMENTS).all(|(n, e)| *n == e.0));
    }

    #[test]
    fn matches() {
        let eff = [("minecraft:efficiency", 3)];
        assert_eq!(matching(eff, &["efficiency"], false, 20, 64), Some(("efficiency", 3)));
        assert_eq!(matching(eff, &["efficiency"], true, 20, 64), None);
        assert_eq!(matching(eff, &["mending"], false, 20, 64), None);
        assert_eq!(matching([("minecraft:mending", 1)], &["mending"], true, 30, 20), None);
        assert_eq!(matching([("minecraft:mending", 1)], &["mending"], true, 20, 20), Some(("mending", 1)));
    }
}
