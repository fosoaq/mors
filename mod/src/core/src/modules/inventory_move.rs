//! Inventory Move: with the inventory or a container open, the movement keys still move the player
//! (Space jumps, the sprint key sprints; sneak stays off, Shift is for shift-clicks). Options:
//! which screens, jump, sneak, sprint, and the arrow keys turning the view.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "inventory_move";
pub const SCREENS: &[&str] = &["inventory", "containers", "all"];

pub fn info() -> Info {
    Info::new(ID, "Inventory Move", Category::Movement, "Walk with the inventory or a container open.")
        .on()
        .setting(
            Setting::choice("screens", "Screens", SCREENS, "containers")
                .help("The inventory only, also containers, or every screen but chat and text fields."),
        )
        .setting(Setting::bool("jump", "Jump", true))
        .setting(Setting::bool("sneak", "Sneak", false).help("Shift sneaks too (it also shift-clicks)."))
        .setting(Setting::bool("sprint", "Sprint", true))
        .setting(Setting::bool("arrows", "Arrows turn", true).help("The arrow keys turn the view."))
        .setting(
            Setting::float("arrow_speed", "Arrow speed", 4.0, 1.0, 20.0, 0.5)
                .unit("°")
                .help("Degrees a tick.")
                .shown_when("arrows", &["on"]),
        )
}
