//! Camera Tweaks: the third person camera's distance (distance, scroll).
//! Not in the menu yet: neither the `camera_distance` API hook nor a `minecraft:camera_distance`
//! modifier changed the distance in the game (2026-11-28); find where the camera reads it first.

use crate::{module::{Category, Info}, setting::Setting};

pub const ID: &str = "camera_tweaks";

pub fn info() -> Info {
    Info::new(ID, "Camera Tweaks", Category::Render, "Sets how far the third person camera stays.")
        .setting(Setting::float("distance", "Distance", 4.0, 1.0, 30.0, 0.5).unit("blocks"))
}
