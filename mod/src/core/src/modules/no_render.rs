//! No Render: things the game draws that get in the way, hidden (hurt camera, fire and in-wall
//! overlays, the underwater view, boss bars, fog, weather, screen shake).

use crate::{
    module::{Category, Info},
    registry::Registry,
    setting::Setting,
};

pub const ID: &str = "no_render";

pub fn info() -> Info {
    Info::new(ID, "No Render", Category::Render, "Hides overlays and effects that get in the way.")
        .safe()
        .setting(Setting::bool("hurt_cam", "Hurt camera", true).help("The view's tilt when hurt."))
        .setting(Setting::bool("fire", "Fire overlay", true))
        .setting(Setting::bool("in_wall", "In-wall overlay", true))
        .setting(Setting::bool("water", "Underwater overlay", false))
        .setting(Setting::bool("boss_bar", "Boss bars", false))
        .setting(Setting::bool("fog", "Fog", false))
        .setting(Setting::bool("weather", "Weather", false).help("Rain, snow and thunder."))
        .setting(Setting::bool("shake", "Screen shake", true))
}

/// Whether No Render hides `what` (a setting id) now.
pub fn hides(r: &Registry, what: &str) -> bool {
    r.is_on(ID) && r.bool(ID, what)
}
