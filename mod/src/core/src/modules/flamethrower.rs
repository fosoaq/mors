//! Flamethrower: the animals near you set alight with flint and steel so they drop cooked meat,
//! and the fire put out after (distance, anti break, put out fire, babies, tick interval,
//! entities).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "flamethrower";

pub fn info() -> Info {
    Info::new(ID, "Flamethrower", Category::World, "Sets nearby animals alight with flint and steel.")
        .setting(Setting::float("distance", "Distance", 5.0, 1.0, 6.0, 0.5).unit(" m"))
        .setting(
            Setting::list("entities", "Entities", &["cow", "pig", "chicken", "sheep", "rabbit", "mooshroom"])
                .of(crate::setting::Ids::Mobs),
        )
        .setting(Setting::bool("babies", "Babies too", false))
        .setting(Setting::bool("put_out", "Put the fire out", true))
        .setting(Setting::bool("anti_break", "Anti break", true).help("Keeps the last uses of the flint and steel."))
        .setting(Setting::int("interval", "Interval", 5, 1, 40).unit(" ticks"))
}

/// Whether a mob kind (`minecraft:cow`) is on the list.
pub fn wanted(list: &[String], kind: &str) -> bool {
    let k = kind.strip_prefix("minecraft:").unwrap_or(kind);
    list.iter().map(|l| l.trim()).any(|l| l.strip_prefix("minecraft:").unwrap_or(l) == k)
}

/// The fires lit and when (server ticks), to be put out.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub lit: Vec<([i32; 3], u64)>,
    pub last: u64,
}

#[cfg(test)]
mod tests {
    #[test]
    fn list() {
        assert!(super::wanted(&["cow".into()], "minecraft:cow"));
        assert!(!super::wanted(&["cow".into()], "minecraft:pig"));
    }
}
