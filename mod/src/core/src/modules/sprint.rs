//! Sprint: always sprints when the player walks (forward, or any way with Omni). It stops in water
//! unless asked.

use crate::{module::{Category, Info}, setting::Setting};

pub const ID: &str = "sprint";

pub fn info() -> Info {
    Info::new(ID, "Sprint", Category::Movement, "Sprints whenever you walk.")
        .setting(Setting::bool("omni", "Omni", false).help("Also sideways and backwards (servers may see it)."))
        .setting(Setting::bool("water", "In water", false).help("Also in water (swimming)."))
}

/// The movement keys this tick, as far as sprinting cares.
#[derive(Clone, Copy, Debug, Default)]
pub struct Keys {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub sneak: bool,
}

/// Whether the sprint key should count as held.
pub fn sprint(keys: Keys, omni: bool) -> bool {
    if keys.sneak {
        return false;
    }
    if omni {
        keys.forward || keys.backward || keys.left || keys.right
    } else {
        keys.forward && !keys.backward
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_only_unless_omni() {
        let fwd = Keys { forward: true, ..Keys::default() };
        let side = Keys { left: true, ..Keys::default() };
        assert!(sprint(fwd, false));
        assert!(!sprint(side, false));
        assert!(sprint(side, true));
        assert!(!sprint(Keys { sneak: true, ..fwd }, true));
        assert!(!sprint(Keys { backward: true, ..fwd }, false), "forward and back cancel");
    }
}
