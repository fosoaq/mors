//! Crystal View: how end crystals look (their size, spin and bounce, and whether the base shows).
//! Four mixins in the game's `end_crystal_geometry` read these: the scale, the age the spin and
//! bob run on, the base's visibility and the colour.

use crate::{
    module::{Category, Info},
    registry::Registry,
    setting::Setting,
};

pub const ID: &str = "crystal_view";

pub fn info() -> Info {
    Info::new(ID, "Crystal View", Category::Render, "Changes how end crystals are drawn.")
        .setting(Setting::float("size", "Size", 1.0, 0.2, 3.0, 0.05).unit("×"))
        .setting(
            Setting::float("speed", "Spin and bounce", 1.0, 0.0, 5.0, 0.05)
                .unit("×")
                .help("0 holds the crystal still."),
        )
        .setting(Setting::bool("base", "Show the base", true))
        .setting(Setting::bool("tinted", "Tint", false))
        .setting(Setting::color("color", "Colour", 0xff4d6dff))
}

fn on(r: &Registry) -> bool {
    r.is_on(ID) && !r.panicked()
}

/// The scale of a crystal: vanilla draws it twice as big as its model.
pub fn scale(r: &Registry, vanilla: f32) -> f32 {
    if on(r) { vanilla * r.float(ID, "size") as f32 } else { vanilla }
}

/// The age the spin and bob run on.
pub fn age(r: &Registry, age: f32) -> f32 {
    if on(r) { age * r.float(ID, "speed") as f32 } else { age }
}

pub fn show_base(r: &Registry, shown: bool) -> bool {
    if on(r) { shown && r.bool(ID, "base") } else { shown }
}

/// The vertex colour (the low byte red) of a crystal, `vanilla` when not tinted.
pub fn color(r: &Registry, vanilla: u32) -> u32 {
    if on(r) && r.bool(ID, "tinted") { to_vertex(r.color(ID, "color")) } else { vanilla }
}

/// RGBA (settings) to the vertex's 0xAABBGGRR.
pub fn to_vertex(rgba: u32) -> u32 {
    let [r, g, b, _] = rgba.to_be_bytes();
    0xff00_0000 | u32::from(b) << 16 | u32::from(g) << 8 | u32::from(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn red_is_the_low_byte() {
        assert_eq!(to_vertex(0xff0000ff), 0xff00_00ff);
        assert_eq!(to_vertex(0x0000ffff), 0xffff_0000);
    }
}
