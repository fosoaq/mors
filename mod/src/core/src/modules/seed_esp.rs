//! Seed ESP & Hunt module definitions: outlines mobs, players, dropped items, arbitrary blocks
//! (in loaded chunks & by world seed), structures, biomes, and structure loot chests (items & books).

use crate::module::{Category, Info};
use crate::setting::Setting;

pub const ID: &str = "seed_esp";
pub const HUNT_ID: &str = "hunt";

pub fn info() -> Info {
    Info::new(
        ID,
        "Seed ESP",
        Category::Render,
        "World-seed ESP for structures, biomes, blocks, loot chest items & books, dropped items, mobs and players.",
    )
    .safe()
    .alias("world_esp")
    .alias("esp_picker")
    .setting(
        Setting::action("open_picker", "Targets", "Pick")
            .help("Choose structures, biomes, blocks, items, loot books, or mobs to highlight or hunt."),
    )
    .setting(
        Setting::int("range", "Block radius", 8, 2, 24)
            .unit("chunks")
            .help("Chunk radius scanned for blocks (8 chunks = 128 blocks; up to 24 chunks = 384 blocks)."),
    )
    .setting(
        Setting::int("count", "Structure count", 5, 1, 50).help("Max nearest locations shown per structure/biome."),
    )
    .setting(
        Setting::bool("by_seed", "Search blocks by seed", true)
            .help("Predict chosen blocks outside or beyond loaded chunks using the world seed."),
    )
    .setting(Setting::bool("tracers", "Tracers", false).help("Draw lines to active Seed ESP targets."))
    .setting(Setting::bool("labels", "Labels", true).help("Show name and distance tags over targets."))
    .setting(
        Setting::bool("gear", "Player gear", true).help("Show armor & held items over players and near crosshair."),
    )
    .setting(
        Setting::bool("freecam_peek", "Freecam peek", true)
            .help("Right-click chests or minecarts in Freecam to preview seed loot."),
    )
}

pub fn hunt_info() -> Info {
    Info::new(
        HUNT_ID,
        "Hunt",
        Category::Render,
        "Compass, beam, tracer and sound pings toward targets marked for Hunt in Seed ESP Picker.",
    )
    .safe()
    .alias("finder")
    .alias("seed_hunt")
    .setting(
        Setting::action("open_picker", "Targets", "Pick")
            .help("Open the Seed ESP picker to choose or pin targets for Hunt."),
    )
    .setting(Setting::bool("ping", "Sound ping", true).help("Play a sound when a hunted target enters range."))
    .setting(
        Setting::bool("compass", "Compass", true)
            .help("Show top-left directional arrow to pinned or nearest hunted target."),
    )
    .setting(Setting::bool("beam", "Beam", true).help("Render vertical beacon beam on nearest hunted target."))
    .setting(Setting::bool("tracer", "Tracer", true).help("Draw tracer line toward nearest hunted target."))
    .setting(
        Setting::bool("action_bar", "Action bar", true)
            .help("Show alerts on the action bar for newly found ships/chests/targets."),
    )
}
