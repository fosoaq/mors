//! Middle Click: the middle mouse button befriends the player under the crosshair, or throws a
//! pearl at nothing (friend, pearl, rocket, exp).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "middle_click";
pub const ACTIONS: &[&str] = &["pearl", "rocket", "exp", "none"];

pub fn info() -> Info {
    Info::new(
        ID,
        "Middle Click",
        Category::Player,
        "Middle click a player to (un)friend them, at nothing to throw a pearl.",
    )
    .setting(Setting::bool("friend", "Friend players", true))
    .setting(Setting::choice("air", "At nothing", ACTIONS, "pearl"))
}

/// The item the action at nothing uses.
pub fn item(action: &str) -> Option<&'static str> {
    Some(match action {
        "pearl" => "minecraft:ender_pearl",
        "rocket" => "minecraft:firework_rocket",
        "exp" => "minecraft:experience_bottle",
        _ => return None,
    })
}
