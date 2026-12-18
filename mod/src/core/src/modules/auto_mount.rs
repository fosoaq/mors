//! Auto Mount: gets on the nearest ride when you are on foot (horses, donkeys, mules, llamas, pigs,
//! striders, camels, boats, minecarts; check saddle; range).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_mount";
pub const RIDES: &[&str] = &[
    "horse",
    "donkey",
    "mule",
    "llama",
    "pig",
    "strider",
    "camel",
    "boat",
    "minecart",
    "skeleton_horse",
    "zombie_horse",
];

pub fn info() -> Info {
    Info::new(ID, "Auto Mount", Category::Movement, "Gets on the nearest ride.")
        .setting(Setting::multi("rides", "Rides", RIDES, &["horse", "donkey", "mule", "boat", "minecart", "camel"]))
        .setting(Setting::float("range", "Range", 4.0, 1.0, 6.0, 0.5).unit("blocks"))
        .setting(Setting::bool("not_sneaking", "Not while sneaking", true).help("Sneak to get off and stay off."))
}

/// The ride group an entity kind belongs to (`boat` for any boat or raft).
pub fn ride(kind: &str) -> Option<&'static str> {
    let k = kind.strip_prefix("minecraft:").unwrap_or(kind);
    if k.ends_with("_boat") || k.ends_with("_raft") || k == "boat" {
        return Some("boat");
    }
    if k == "minecart" {
        return Some("minecart");
    }
    RIDES.iter().copied().find(|r| *r == k)
}

#[derive(Default)]
pub struct State {
    pub wait: u32,
}

#[cfg(test)]
mod tests {
    #[test]
    fn rides() {
        assert_eq!(super::ride("minecraft:oak_boat"), Some("boat"));
        assert_eq!(super::ride("minecraft:bamboo_raft"), Some("boat"));
        assert_eq!(super::ride("minecraft:horse"), Some("horse"));
        assert_eq!(super::ride("minecraft:zombie"), None);
    }
}
