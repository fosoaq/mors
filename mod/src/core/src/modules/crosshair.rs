//! Crosshair: the game's crosshair replaced by a drawn one (width, height, offset, color,
//! background).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "crosshair";

pub fn info() -> Info {
    Info::new(ID, "Crosshair", Category::Render, "Draws a crosshair of your own in place of the game's.")
        .safe()
        .setting(Setting::choice("style", "Style", &["cross", "dot", "plus dot", "none"], "cross"))
        .setting(Setting::float("length", "Length", 4.0, 1.0, 16.0, 0.5).unit("px"))
        .setting(Setting::float("gap", "Gap", 2.0, 0.0, 12.0, 0.5).unit("px"))
        .setting(Setting::float("thickness", "Thickness", 1.0, 0.5, 4.0, 0.5).unit("px"))
        .setting(Setting::color("color", "Color", 0xFFFFFFFF))
        .setting(Setting::bool("outline", "Outline", true))
        .setting(Setting::color("outline_color", "Outline color", 0x000000B4).shown_when("outline", &["on"]))
}

/// The crosshair's rectangles (`[x, y, w, h]`, GUI pixels) around the screen's centre `c`:
/// the arms first, then the dot.
pub fn rects(style: &str, c: [f32; 2], length: f32, gap: f32, t: f32) -> Vec<[f32; 4]> {
    let mut out = Vec::new();
    let h = t / 2.0;
    if matches!(style, "cross" | "plus dot") {
        out.push([c[0] - gap - length, c[1] - h, length, t]);
        out.push([c[0] + gap, c[1] - h, length, t]);
        out.push([c[0] - h, c[1] - gap - length, t, length]);
        out.push([c[0] - h, c[1] + gap, t, length]);
    }
    if matches!(style, "dot" | "plus dot") {
        out.push([c[0] - h, c[1] - h, t, t]);
    }
    out
}

/// `rgba` as the ARGB the draw calls take.
pub fn argb(rgba: u32) -> u32 {
    (rgba >> 8) | (rgba << 24)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cross_has_four_arms_clear_of_the_centre() {
        let r = rects("cross", [100.0, 50.0], 4.0, 2.0, 1.0);
        assert_eq!(r.len(), 4);
        assert_eq!(r[1], [102.0, 49.5, 4.0, 1.0]);
        assert_eq!(rects("plus dot", [0.0, 0.0], 4.0, 2.0, 2.0).len(), 5);
        assert!(rects("none", [0.0, 0.0], 4.0, 2.0, 1.0).is_empty());
        assert_eq!(argb(0x11223344), 0x44112233);
    }
}
