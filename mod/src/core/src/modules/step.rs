//! Step: steps up whole blocks (height, active when sneaking / not sneaking) through the game's
//! own `step_height` attribute; a Jump mode (hops up) for servers that watch the step height.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "step";
pub const MODES: &[&str] = &["vanilla", "jump"];
pub const WHEN: &[&str] = &["always", "sneaking", "not_sneaking"];
/// The game's own step height (`minecraft:step_height`'s default for players).
pub const DEFAULT_HEIGHT: f64 = 0.6;

pub fn info() -> Info {
    Info::new(ID, "Step", Category::Movement, "Walks up blocks as if they were slabs.")
        .setting(
            Setting::choice("mode", "Mode", MODES, "vanilla")
                .help("Vanilla: a higher step. Jump: hops up when you walk into a block."),
        )
        .setting(Setting::float("height", "Height", 1.0, 0.6, 3.0, 0.1).unit("blocks").shown_when("mode", &["vanilla"]))
        .setting(Setting::choice("when", "Active when", WHEN, "always"))
}

/// Whether Step works now.
pub fn active(when: &str, sneaking: bool) -> bool {
    match when {
        "sneaking" => sneaking,
        "not_sneaking" => !sneaking,
        _ => true,
    }
}

/// The modifier added to `step_height` so it reaches `height`.
pub fn extra(height: f64) -> f64 {
    (height - DEFAULT_HEIGHT).max(0.0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn when_and_extra() {
        assert!(super::active("always", true));
        assert!(!super::active("sneaking", false));
        assert!(super::active("not_sneaking", false));
        assert!((super::extra(1.0) - 0.4).abs() < 1e-9);
        assert_eq!(super::extra(0.3), 0.0);
    }
}
