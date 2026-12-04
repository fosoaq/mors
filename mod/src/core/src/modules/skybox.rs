//! Skybox: the sky replaced by Mors' own, drawn by a shader right after the game's sky and
//! before the terrain (Aurora and Plasma, colour, brightness, speed, spin); the shaders are Mors'
//! own (`sky_aurora.wgsl`, `sky_plasma.wgsl`).

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::Look,
    setting::Setting,
};

pub const ID: &str = "skybox";

/// How far the sky's box is from the eye: well inside any far plane.
pub const DISTANCE: f64 = 60.0;

pub fn info() -> Info {
    Info::new(ID, "Skybox", Category::Render, "Replaces the sky with an aurora or drifting plasma.")
        .setting(Setting::choice("look", "Look", &["Aurora", "Plasma"], "Aurora"))
        .setting(Setting::color("color", "Colour", 0x3dffb0ff))
        .setting(Setting::int("brightness", "Brightness", 100, 20, 300).unit(" %"))
        .setting(Setting::float("speed", "Speed", 1.0, 0.0, 5.0, 0.05).unit("×"))
        .setting(Setting::bool("stars", "Stars", true))
        .setting(Setting::bool("overworld", "Overworld only", true).help("The Nether and the End keep their own."))
}

/// What to draw this frame: the look, ARGB colour, and the shader's `uv` (speed, ±brightness).
pub fn sky(r: &Registry, dimension: &str) -> Option<(Look, u32, [f32; 2])> {
    if !r.is_on(ID) || r.panicked() || (r.bool(ID, "overworld") && dimension != "minecraft:overworld") {
        return None;
    }
    let look = if r.choice(ID, "look") == "Plasma" { Look::SkyPlasma } else { Look::SkyAurora };
    let bright = r.int(ID, "brightness") as f32 / 100.0;
    let uv = [r.float(ID, "speed") as f32, if r.bool(ID, "stars") { bright } else { -bright }];
    Some((look, 0xFF00_0000 | r.color(ID, "color") >> 8, uv))
}

/// The six faces of the box round `eye`, each facing in.
pub fn faces(eye: [f64; 3]) -> [[[f64; 3]; 4]; 6] {
    let lo = eye.map(|v| v - DISTANCE);
    let hi = eye.map(|v| v + DISTANCE);
    crate::scene::box_faces(lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_surrounds_the_eye() {
        let eye = [10.0, 70.0, -5.0];
        for face in faces(eye) {
            for c in face {
                let far = (0..3).map(|i| (c[i] - eye[i]).abs()).fold(0.0, f64::max);
                assert_eq!(far, DISTANCE, "every corner on the box");
            }
        }
    }
}
