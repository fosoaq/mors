//! Chams: players and mobs drawn over the terrain in a colour, so you see them through walls
//! (entities, colour, ignore self); targets and colours as Mors' ESP.

use crate::{
    module::{Category, Info},
    registry::Registry,
    setting::Setting,
    world::{Class, Entity},
};

pub const ID: &str = "chams";

pub const TARGETS: &[&str] = &["Players", "Hostile", "Passive", "Other"];

pub fn info() -> Info {
    Info::new(ID, "Chams", Category::Render, "Draws players and mobs through walls.")
        .setting(Setting::multi("targets", "Targets", TARGETS, &["Players"]))
        .setting(Setting::bool("invisible", "Invisible", true).help("Also players and mobs hidden by Invisibility."))
        .setting(Setting::float("range", "Range", 128.0, 8.0, 512.0, 8.0).unit(" m"))
        .setting(Setting::color("players", "Players", 0xff5d6c99).group("Colours"))
        .setting(Setting::color("friends", "Friends", 0x5dffa099).group("Colours"))
        .setting(Setting::color("hostile", "Hostile", 0xffb34799).group("Colours"))
        .setting(Setting::color("passive", "Passive", 0x7fd0ff99).group("Colours"))
        .setting(Setting::color("other", "Other", 0xc8c8c899).group("Colours"))
}

/// The vertex colour Chams draws `e` in, seen from `eye`; None when it isn't drawn.
pub fn see_through(r: &Registry, e: &Entity, eye: [f64; 3]) -> Option<u32> {
    if !r.is_on(ID) || !e.alive || e.spectator || (e.invisible && !r.bool(ID, "invisible")) {
        return None;
    }
    let (wanted, setting) = match e.class {
        Class::Player if e.name.as_deref().is_some_and(|n| r.is_friend(n, None)) => ("Players", "friends"),
        Class::Player => ("Players", "players"),
        Class::Hostile => ("Hostile", "hostile"),
        Class::Passive => ("Passive", "passive"),
        Class::Other => ("Other", "other"),
    };
    (r.has(ID, "targets", wanted) && e.distance(eye) <= r.float(ID, "range"))
        .then(|| vertex_color(r.color(ID, setting)))
}

/// A Mors RGBA colour as a vertex's (ABGR, little end red).
pub fn vertex_color(rgba: u32) -> u32 {
    let [r, g, b, a] = rgba.to_be_bytes();
    u32::from_le_bytes([r, g, b, a])
}

#[cfg(test)]
mod tests {
    #[test]
    fn rgba_turns_into_the_vertex_order() {
        assert_eq!(super::vertex_color(0x11223344), 0x44332211);
    }
}
