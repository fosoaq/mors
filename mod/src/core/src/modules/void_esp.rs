//! Void ESP: holes in the bedrock floor (and the Nether's roof) you could fall through (range,
//! colour).

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape, argb},
    setting::Setting,
};

pub const ID: &str = "void_esp";

pub fn info() -> Info {
    Info::new(ID, "Void ESP", Category::Render, "Shows holes in the bedrock floor.")
        .safe()
        .setting(Setting::int("range", "Range", 24, 4, 64).unit(" m"))
        .setting(Setting::color("color", "Colour", 0xff3b3bff))
}

pub fn draw(r: &Registry, holes: &[[i32; 3]], scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let c = r.color(ID, "color");
    for h in holes {
        let min = [f64::from(h[0]), f64::from(h[1]), f64::from(h[2])];
        let max = [min[0] + 1.0, min[1] + 1.0, min[2] + 1.0];
        scene.add(Shape::Outline { min, max, color: argb(c, Some(0xff)), width: 1.5 }, true);
        scene.add(Shape::Fill { min, max, color: argb(c, Some(60)) }, true);
    }
}
