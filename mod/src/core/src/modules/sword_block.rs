//! Sword Block: a sword held with the use key down is carried as a blocking arm, third person
//! and first person, the old 1.8 sword block. It is only the look: the server is told nothing,
//! and nothing is blocked.

use crate::{
    module::{Category, Info},
    registry::Registry,
    setting::Setting,
};

pub const ID: &str = "sword_block";

pub fn info() -> Info {
    Info::new(
        ID,
        "Sword Block",
        Category::Render,
        "Carries a sword you use (right click) with the blocking arm, as in 1.8.",
    )
    .setting(Setting::bool("third", "Third person", true).help("Your body seen from outside (F5)."))
    .setting(Setting::bool("first", "First person", true).help("The hand tilts the sword across the body."))
    .setting(
        Setting::bool("always", "Without the use key", false)
            .help("The block pose is held whenever a sword is in your hand."),
    )
}

/// Whether the item (a full id) is carried this way.
pub fn applies(item: &str) -> bool {
    item.rsplit(':').next().is_some_and(|n| n.ends_with("_sword"))
}

/// How the first-person hand is moved while blocking: translation (blocks), rotation (degrees).
pub const HAND_TRANSLATION: [f32; 3] = [-0.25, 0.1, 0.0];
pub const HAND_ROTATION: [f32; 3] = [10.0, 40.0, -20.0];

pub fn wants(r: &Registry, first_person: bool) -> bool {
    r.is_on(ID) && !r.panicked() && r.bool(ID, if first_person { "first" } else { "third" })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swords_only() {
        assert!(applies("minecraft:iron_sword"));
        assert!(applies("netherite_sword"));
        assert!(!applies("minecraft:sword_fish"));
        assert!(!applies("minecraft:iron_axe"));
    }
}
