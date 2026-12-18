//! Entity Control: the mount you ride, steered your way (spoof saddle — only older servers accept
//! it —, speed in blocks a second, only on the ground, in water, fly, ride without a saddle).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "entity_control";

pub fn info() -> Info {
    Info::new(ID, "Entity Control", Category::Movement, "Steers and speeds up the animal you ride.")
        .setting(
            Setting::bool("saddle", "Spoof saddle", false)
                .help("Steer without a saddle; only older servers take the moves."),
        )
        .setting(Setting::bool("speed", "Speed", true))
        .setting(Setting::float("speed_value", "Speed (blocks/s)", 12.0, 1.0, 50.0, 0.5).shown_when("speed", &["on"]))
        .setting(Setting::bool("ground", "Only on the ground", false).shown_when("speed", &["on"]))
        .setting(Setting::bool("water", "In water too", true).shown_when("speed", &["on"]))
        .setting(Setting::bool("fly", "Fly", false).help("Jump rises, sprint sinks."))
        .setting(Setting::float("vertical", "Vertical speed", 0.4, 0.05, 2.0, 0.05).shown_when("fly", &["on"]))
}

/// The mounts a rider's client can steer (`moved_by_rider`, the happy ghast aside).
pub fn rideable(kind: &str) -> bool {
    matches!(
        kind.strip_prefix("minecraft:").unwrap_or(kind),
        "horse" | "donkey" | "mule" | "skeleton_horse" | "zombie_horse" | "camel" | "camel_husk" | "pig" | "strider"
    )
}
