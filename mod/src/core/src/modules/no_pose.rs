//! No Pose: keeps poses old servers don't know (No swim: the client's player never takes the
//! swimming or crawling pose; Sneak height: the sneaking box of 1.8, 1.9 or 1.15 and later).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "no_pose";

pub const SNEAK: &[&str] = &["1.8", "1.9", "1.15"];

pub fn info() -> Info {
    Info::new(ID, "No Pose", Category::Movement, "Keeps poses old servers don't have.")
        .setting(
            Setting::bool("no_swim", "No swim", false)
                .help("You never lie down to swim or crawl: you stay standing (or sneaking)."),
        )
        .setting(
            Setting::choice("sneak_height", "Sneak height", SNEAK, "1.15")
                .help("Your box while sneaking: 1.8 keeps your full height, 1.9 is 1.65 blocks, 1.15 and later 1.5."),
        )
}

/// The sneaking box (width, height, eye height) of `version`, None for today's.
pub fn sneak_size(version: &str, scale: f32) -> Option<[f32; 3]> {
    let (height, eye) = match version {
        "1.8" => (1.8, 1.54),
        "1.9" => (1.65, 1.54),
        _ => return None,
    };
    Some([0.6 * scale, height * scale, eye * scale])
}

#[cfg(test)]
mod tests {
    #[test]
    fn todays_sneak_is_left_alone() {
        assert_eq!(super::sneak_size("1.15", 1.0), None);
        assert_eq!(super::sneak_size("1.8", 1.0), Some([0.6, 1.8, 1.54]));
    }
}
