//! Fog: the distance fog where you want it and in your colour (distance, colour, tint, off while
//! zooming); no fog at all is No Render's.

use crate::{
    module::{Category, Info},
    registry::Registry,
    setting::Setting,
};

pub const ID: &str = "fog";

pub fn info() -> Info {
    Info::new(ID, "Fog", Category::Render, "Sets how far the fog starts and its colour.")
        .setting(Setting::int("distance", "Distance", 192, 16, 1024).unit(" m").help("Where the fog is whole."))
        .setting(Setting::color("color", "Colour", 0xff9a4dff))
        .setting(Setting::int("tint", "Tint", 35, 0, 100).unit(" %").help("How much of the colour goes into the fog."))
        .setting(Setting::bool("zoom", "Off while zooming", true))
}

/// The fog's colour (0..1 RGBA, as the game's: not linear) and its render-distance start and end, as Fog wants them;
/// None leaves the game's.
pub fn apply(r: &Registry, zooming: bool, color: [f32; 4], start: f32, end: f32) -> Option<([f32; 4], f32, f32)> {
    if !r.is_on(ID) || (zooming && r.bool(ID, "zoom")) {
        return None;
    }
    let to = r.int(ID, "distance") as f32;
    // The game's fog keeps its shape: the start the same fraction of the end.
    let ratio = if end > 0.0 { (start / end).clamp(0.0, 1.0) } else { 0.9 };
    let t = r.int(ID, "tint") as f32 / 100.0;
    let rgba = r.color(ID, "color");
    let want = [rgba >> 24, rgba >> 16, rgba >> 8].map(|c| (c & 0xff) as f32 / 255.0);
    let mixed = [0, 1, 2].map(|i| color[i] + (want[i] - color[i]) * t);
    Some(([mixed[0], mixed[1], mixed[2], color[3]], to * ratio, to))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fog_moves_and_takes_the_colour() {
        let mut r = Registry::new(vec![info()]);
        assert_eq!(apply(&r, false, [0.5; 4], 100.0, 200.0), None);
        r.set_on(0, true);
        let (c, start, end) = apply(&r, false, [0.0, 0.0, 0.0, 1.0], 100.0, 200.0).unwrap();
        assert_eq!((start, end), (96.0, 192.0));
        assert!(c[0] > c[1] && c[1] > c[2] && c[3] == 1.0, "amber: {c:?}");
        assert_eq!(apply(&r, true, [0.5; 4], 100.0, 200.0), None, "zooming");
    }
}
