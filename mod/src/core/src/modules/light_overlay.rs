//! Light Overlay: the blocks around you where hostile mobs can spawn — red where they always can
//! (no light at all), yellow where they can at night (lit by the sky only): horizontal and
//! vertical range, see through, colours.

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape, argb},
    setting::Setting,
};

pub const ID: &str = "light_overlay";

pub fn info() -> Info {
    Info::new(ID, "Light Overlay", Category::Render, "Marks where hostile mobs can spawn.")
        .safe()
        .setting(Setting::int("horizontal", "Horizontal range", 12, 2, 32).unit("blocks"))
        .setting(Setting::int("vertical", "Vertical range", 8, 2, 32).unit("blocks"))
        .setting(
            Setting::bool("night", "Night spots", true)
                .help("Also where only the sky lights the block (spawns at night)."),
        )
        .setting(Setting::bool("through", "Through walls", false))
        .setting(Setting::color("color", "Color", 0xFF3030FF))
        .setting(Setting::color("night_color", "Night color", 0xFFD020FF))
}

/// A spot's danger from its light (`sky << 4 | block`): `Some(true)` always, `Some(false)` at
/// night, `None` never (any block light keeps hostiles away since 1.18).
pub fn danger(light: u8) -> Option<bool> {
    if light & 15 > 0 {
        return None;
    }
    Some(light >> 4 == 0)
}

pub fn draw(r: &Registry, spots: &[([i32; 3], bool)], scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let (night, through) = (r.bool(ID, "night"), r.bool(ID, "through"));
    let (always_c, night_c) = (r.color(ID, "color"), r.color(ID, "night_color"));
    for &(p, always) in spots {
        if !always && !night {
            continue;
        }
        let c = argb(if always { always_c } else { night_c }, Some(0xff));
        let y = f64::from(p[1]) + 0.02;
        let (x0, z0) = (f64::from(p[0]) + 0.15, f64::from(p[2]) + 0.15);
        let (x1, z1) = (x0 + 0.7, z0 + 0.7);
        scene.add(Shape::Line { from: [x0, y, z0], to: [x1, y, z1], color: c, width: 1.5 }, through);
        scene.add(Shape::Line { from: [x1, y, z0], to: [x0, y, z1], color: c, width: 1.5 }, through);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn danger_from_light() {
        assert_eq!(super::danger(0x00), Some(true));
        assert_eq!(super::danger(0xF0), Some(false));
        assert_eq!(super::danger(0x01), None);
    }
}
