//! Auto Breed: feeds the grown animals around you their breeding food from the hotbar (entities,
//! range, hand, mob age filter).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_breed";

pub fn info() -> Info {
    Info::new(ID, "Auto Breed", Category::World, "Feeds nearby animals so they breed.")
        .setting(
            Setting::list("entities", "Animals", &[])
                .of(crate::setting::Ids::Mobs)
                .help("Entity ids (minecraft:cow…); empty: every animal that breeds."),
        )
        .setting(Setting::float("range", "Range", 4.0, 1.0, 6.0, 0.5).unit("blocks"))
        .setting(Setting::int("delay", "Delay", 4, 0, 20).unit("ticks"))
}

/// The foods an animal breeds on.
pub fn foods(kind: &str) -> &'static [&'static str] {
    match kind.strip_prefix("minecraft:").unwrap_or(kind) {
        "cow" | "mooshroom" | "sheep" | "goat" => &["minecraft:wheat"],
        "pig" => &["minecraft:carrot", "minecraft:potato", "minecraft:beetroot"],
        "chicken" => &[
            "minecraft:wheat_seeds",
            "minecraft:melon_seeds",
            "minecraft:pumpkin_seeds",
            "minecraft:beetroot_seeds",
            "minecraft:torchflower_seeds",
            "minecraft:pitcher_pod",
        ],
        "horse" | "donkey" => {
            &["minecraft:golden_carrot", "minecraft:golden_apple", "minecraft:enchanted_golden_apple"]
        }
        "rabbit" => &["minecraft:carrot", "minecraft:golden_carrot", "minecraft:dandelion"],
        "llama" | "trader_llama" => &["minecraft:hay_block"],
        "cat" | "ocelot" => &["minecraft:cod", "minecraft:salmon"],
        "wolf" => &[
            "minecraft:cooked_beef",
            "minecraft:beef",
            "minecraft:cooked_porkchop",
            "minecraft:porkchop",
            "minecraft:cooked_chicken",
            "minecraft:chicken",
        ],
        "fox" => &["minecraft:sweet_berries", "minecraft:glow_berries"],
        "panda" => &["minecraft:bamboo"],
        "turtle" => &["minecraft:seagrass"],
        "strider" => &["minecraft:warped_fungus"],
        "hoglin" => &["minecraft:crimson_fungus"],
        "frog" => &["minecraft:slime_ball"],
        "camel" => &["minecraft:cactus"],
        "sniffer" => &["minecraft:torchflower_seeds"],
        "armadillo" => &["minecraft:spider_eye"],
        "bee" => &["minecraft:dandelion", "minecraft:poppy", "minecraft:sunflower"],
        "axolotl" => &["minecraft:tropical_fish_bucket"],
        _ => &[],
    }
}

/// Whether the list lets `kind` be fed (empty list: all).
pub fn wanted(list: &[String], kind: &str) -> bool {
    let short = kind.strip_prefix("minecraft:").unwrap_or(kind);
    list.is_empty() || list.iter().any(|l| l.trim().strip_prefix("minecraft:").unwrap_or(l.trim()) == short)
}

/// Animals fed, by entity id, with the tick they were (breeding waits five minutes).
#[derive(Default)]
pub struct State {
    pub fed: Vec<(u32, u64)>,
    pub wait: u32,
}

/// Ticks before an animal is fed again (the game's breeding cooldown).
pub const COOLDOWN: u64 = 6000;

#[cfg(test)]
mod tests {
    #[test]
    fn foods() {
        assert!(super::foods("minecraft:cow").contains(&"minecraft:wheat"));
        assert!(super::foods("minecraft:zombie").is_empty());
        assert!(super::wanted(&[], "minecraft:pig") && super::wanted(&["pig".into()], "minecraft:pig"));
    }
}
