//! Extinguish: when you burn, a water bucket from the hotbar is poured at your feet and picked
//! back up (cooldown, not during combat).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "extinguish";

pub fn info() -> Info {
    Info::new(ID, "Extinguish", Category::Player, "Puts you out with a water bucket when you burn.")
        .setting(Setting::float("cooldown", "Cooldown", 1.0, 0.0, 10.0, 0.5).unit("s"))
        .setting(Setting::bool("not_in_combat", "Not during combat", false).help("Not while Kill Aura has a target."))
        .setting(Setting::bool("pick_up", "Pick the water up", true))
}

/// Where Extinguish is in pouring the water.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Idle,
    /// Poured: picked up after these ticks.
    Poured(u32),
    /// Waiting this many ticks before it may pour again.
    Cooling(u32),
}
