//! Seed Cracker: recovers the 64-bit world seed across all three dimensions or verifies manual entries.

use crate::module::{Category, Info};
use crate::setting::Setting;

pub const ID: &str = "seed_cracker";

pub fn info() -> Info {
    Info::new(
        ID,
        "Seed Cracker",
        Category::World,
        "Recovers the world seed from End, Overworld and Nether structures or verifies known seeds against the server hash.",
    )
    .on()
    .safe()
    .alias("world_seed")
    .alias("seed")
    .setting(Setting::action("open_gui", "Seed window", "Open").help("Enter a known world seed, copy the solved seed, or inspect collected clues."))
    .setting(Setting::bool("hud", "HUD status", true).help("Show cracking progress on the HUD while the seed is unknown."))
    .setting(Setting::bool("auto_crack", "Auto crack", true).help("Run the multi-dimension solver automatically once enough clues are seen."))
    .setting(Setting::bool("import_seedcrackerx", "Import SeedCrackerX", true).help("Read matching worlds from SeedCrackerX's known_seeds.txt."))
}
