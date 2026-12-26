//! Slippy: the blocks under you are as slippery as you set (friction, list mode, ignored / allowed
//! blocks). Only your own movement slides; mobs, items and boats keep the blocks' own friction.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "slippy";

pub fn info() -> Info {
    Info::new(ID, "Slippy", Category::Movement, "Makes the blocks you walk on slippery.")
        .setting(
            Setting::float("friction", "Friction", 1.0, 0.01, 1.1, 0.01)
                .help("Ice is 0.98, most blocks 0.6; above 1 you speed up."),
        )
        .setting(Setting::choice("list_mode", "List mode", &["blacklist", "whitelist"], "blacklist"))
        .setting(
            Setting::list("ignored", "Ignored blocks", &[])
                .of(crate::setting::Ids::Blocks)
                .shown_when("list_mode", &["blacklist"])
                .help("Block ids you keep your grip on."),
        )
        .setting(
            Setting::list("allowed", "Allowed blocks", &["ice", "packed_ice"])
                .of(crate::setting::Ids::Blocks)
                .shown_when("list_mode", &["whitelist"])
                .help("The only block ids that slide."),
        )
}

/// Whether a block (`minecraft:stone`) slides under the list mode and its list.
pub fn slides(mode: &str, list: &[String], block: &str) -> bool {
    let name = block.strip_prefix("minecraft:").unwrap_or(block);
    let listed =
        list.iter().map(|l| l.trim()).any(|l| !l.is_empty() && l.strip_prefix("minecraft:").unwrap_or(l) == name);
    if mode == "whitelist" { listed } else { !listed }
}

/// What the friction hook needs, set by the game side each tick.
#[derive(Default)]
pub struct State {
    /// The friction to give, while the module is on.
    pub friction: Option<f32>,
    /// The local player's entity id.
    pub me: u32,
    /// Per block state id: whether it slides (built again when the lists change).
    pub states: Vec<bool>,
    /// The settings `states` was built from.
    pub built: Option<(String, Vec<String>)>,
}

impl State {
    /// The friction for the local player standing on `state`, if Slippy changes it.
    pub fn friction(&self, entity: u32, state: u32) -> Option<f32> {
        let f = self.friction?;
        (entity == self.me && self.states.get(state as usize).copied().unwrap_or(false)).then_some(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists() {
        let l = vec!["ice".to_string(), "minecraft:slime_block".to_string()];
        assert!(slides("whitelist", &l, "minecraft:ice"));
        assert!(slides("whitelist", &l, "minecraft:slime_block"));
        assert!(!slides("whitelist", &l, "minecraft:stone"));
        assert!(!slides("blacklist", &l, "minecraft:ice"));
        assert!(slides("blacklist", &l, "minecraft:stone"));
        assert!(slides("blacklist", &l, "minecraft:blue_ice"));
    }

    #[test]
    fn only_the_player() {
        let s = State { friction: Some(0.98), me: 7, states: vec![false, true], built: None };
        assert_eq!(s.friction(7, 1), Some(0.98));
        assert_eq!(s.friction(7, 0), None);
        assert_eq!(s.friction(8, 1), None);
        assert_eq!(s.friction(7, 99), None);
        assert_eq!(State { friction: None, ..s }.friction(7, 1), None);
    }
}
