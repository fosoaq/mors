//! Trigger Bot: attacks what the crosshair is on (charge, only weapons, targets); friends are
//! never hit.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "trigger_bot";

pub fn info() -> Info {
    Info::new(ID, "Trigger Bot", Category::Combat, "Attacks the entity your crosshair is on.")
        .setting(Setting::bool("players", "Players", true))
        .setting(Setting::bool("hostile", "Hostile mobs", true))
        .setting(Setting::bool("passive", "Passive mobs", false))
        .setting(Setting::bool("charge", "Wait for charge", true).help("Hits only at a full charge (full damage)."))
        .setting(Setting::bool("weapon_only", "Only with a weapon", false))
        .setting(Setting::bool("crits", "Only critical hits", false).help("Hits only while falling (a critical hit)."))
}
