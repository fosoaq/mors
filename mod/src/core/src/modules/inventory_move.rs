//! Inventory Move: with the inventory or a container open, the movement keys still move the player
//! (Space jumps, the sprint key sprints; sneak stays off, Shift is for shift-clicks).

use crate::{module::{Category, Info}, setting::Setting};

pub const ID: &str = "inventory_move";

pub fn info() -> Info {
    Info::new(ID, "Inventory Move", Category::Movement, "Walk with the inventory or a container open.")
        .on()
        .setting(Setting::bool("jump", "Jump", true))
}
