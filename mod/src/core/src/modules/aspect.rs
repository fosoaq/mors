//! Aspect: the world drawn with another width over height than the window's (the
//! stretched-resolution trick: 4:3 on a wide screen). The HUD and your hand keep the window's
//! ratio; the frustum follows, so nothing at the edges is cut away. Reads the fork's replaceable
//! `gfx::world_aspect`.

use crate::{
    module::{Category, Info},
    registry::Registry,
    setting::Setting,
};

pub const ID: &str = "aspect";

const PRESETS: [(&str, f32); 7] = [
    ("4:3", 4.0 / 3.0),
    ("5:4", 1.25),
    ("1:1", 1.0),
    ("16:9", 16.0 / 9.0),
    ("21:9", 21.0 / 9.0),
    ("32:9", 32.0 / 9.0),
    ("3:4", 0.75),
];

const NAMES: [&str; 8] = ["Custom", "4:3", "5:4", "1:1", "16:9", "21:9", "32:9", "3:4"];

pub fn info() -> Info {
    Info::new(ID, "Aspect", Category::Render, "Draws the world with another aspect ratio than the window's.")
        .setting(Setting::choice("preset", "Ratio", &NAMES, "4:3"))
        .setting(
            Setting::float("custom", "Custom ratio", 1.33, 0.4, 4.0, 0.01)
                .help("Width over height, used when the ratio is Custom."),
        )
}

/// The world's aspect ratio for a window of `window`.
pub fn ratio(r: &Registry, window: f32) -> f32 {
    if !r.is_on(ID) || r.panicked() {
        return window;
    }
    let preset = r.choice(ID, "preset");
    let wanted = PRESETS.iter().find(|p| p.0 == preset).map_or_else(|| r.float(ID, "custom") as f32, |p| p.1);
    if wanted.is_finite() && wanted > 0.1 { wanted } else { window }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_names_are_custom_then_the_presets() {
        assert!(NAMES[1..].iter().zip(PRESETS).all(|(n, p)| *n == p.0));
    }
    #[test]
    fn presets_are_width_over_height() {
        assert!((PRESETS[0].1 - 1.3333).abs() < 1e-3);
        assert!(PRESETS.iter().all(|p| {
            let (w, h) = p.0.split_once(':').unwrap();
            (w.parse::<f32>().unwrap() / h.parse::<f32>().unwrap() - p.1).abs() < 1e-3
        }));
    }
}
