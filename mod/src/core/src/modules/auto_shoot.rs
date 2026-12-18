//! Auto Shoot: snowballs, eggs and wind charges from your hotbar thrown at the nearest target,
//! aimed in the throw itself (the view doesn't turn), leading a moving one (range, the throwables,
//! the delay, gravity per item, not while Kill Aura fights).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_shoot";

pub const ITEMS: &[&str] = &["snowball", "egg", "wind_charge"];

pub fn info() -> Info {
    Info::new(ID, "Auto Shoot", Category::Combat, "Throws snowballs, eggs and wind charges at targets.")
        .setting(Setting::multi("targets", "Targets", crate::modules::aim_assist::TARGETS, &["players"]))
        .setting(Setting::multi("items", "Items", ITEMS, &["snowball", "egg"]))
        .setting(Setting::float("range", "Range", 10.0, 3.0, 40.0, 0.5).unit(" m"))
        .setting(Setting::int("fov", "FOV", 360, 10, 360).unit("°"))
        .setting(Setting::int("delay", "Delay", 4, 0, 40).unit(" ticks"))
        .setting(Setting::bool("not_fighting", "Not while Kill Aura fights", true))
}

/// A throwable's launch speed and fall a tick (`ThrowableProjectile`; wind charges fly straight).
pub fn ballistics(item: &str) -> (f64, f64) {
    match item.strip_prefix("minecraft:").unwrap_or(item) {
        "wind_charge" => (1.5, 0.0),
        _ => (1.5, 0.03),
    }
}
