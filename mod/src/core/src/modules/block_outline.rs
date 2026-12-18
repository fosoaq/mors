//! Block Outline: the block you look at outlined in your colour, through walls if you like
//! (sides, lines, colours).

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape, argb},
    setting::Setting,
};

pub const ID: &str = "block_outline";

pub fn info() -> Info {
    Info::new(ID, "Block Outline", Category::Render, "Outlines the block you look at in your colour.")
        .safe()
        .setting(Setting::color("color", "Colour", 0xff9a4dff))
        .setting(Setting::int("fill", "Fill", 40, 0, 255))
        .setting(Setting::float("width", "Line width", 2.0, 1.0, 5.0, 0.5))
}

pub fn draw(r: &Registry, block: Option<[i32; 3]>, scene: &mut Scene) {
    let Some(b) = block.filter(|_| r.is_on(ID)) else { return };
    let c = r.color(ID, "color");
    let (min, max) = (
        [f64::from(b[0]) - 0.002, f64::from(b[1]) - 0.002, f64::from(b[2]) - 0.002],
        [f64::from(b[0]) + 1.002, f64::from(b[1]) + 1.002, f64::from(b[2]) + 1.002],
    );
    scene.add(Shape::Outline { min, max, color: argb(c, Some(0xff)), width: r.float(ID, "width") as f32 }, false);
    let fill = r.int(ID, "fill").clamp(0, 255) as u8;
    if fill > 0 {
        scene.add(Shape::Fill { min, max, color: argb(c, Some(fill)) }, false);
    }
}
