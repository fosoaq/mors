//! No Render: things the game draws that get in the way, hidden (hurt camera, fire and in-wall
//! overlays, the underwater view, boss bars, fog, weather, screen shake, scoreboard, titles,
//! potion icons, held item name, hand).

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
        .setting(Setting::bool("scoreboard", "Scoreboard", false).group("HUD"))
        .setting(Setting::bool("title", "Titles", false).group("HUD"))
        .setting(Setting::bool("action_bar", "Action bar", false).group("HUD"))
        .setting(Setting::bool("effects_hud", "Effect icons", false).group("HUD"))
        .setting(Setting::bool("held_name", "Held item name", false).group("HUD"))
        .setting(Setting::bool("hand", "Hand", false).help("The first person hand and held item."))
}

/// Whether No Render hides `what` (a setting id) now.
pub fn hides(r: &Registry, what: &str) -> bool {
    r.is_on(ID) && r.bool(ID, what)
}

/// The HUD layer (`minecraft:…`) No Render's setting `what` hides, if any.
pub fn layer_setting(layer: &str) -> Option<&'static str> {
    Some(match layer {
        "minecraft:scoreboard_sidebar" => "scoreboard",
        "minecraft:title" => "title",
        "minecraft:overlay_message" => "action_bar",
        "minecraft:effects" => "effects_hud",
        "minecraft:selected_item_name" => "held_name",
        _ => return None,
    })
}
