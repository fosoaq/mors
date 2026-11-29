//! City ESP: the block around the nearest enemy's hole that a crystal would need dug first,
//! drawn (side and line colours; Auto City's choice of the block: the nearest side that isn't
//! bedrock and can be mined).

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{argb, Scene, Shape},
    setting::Setting,
};

pub const ID: &str = "city_esp";

pub fn info() -> Info {
    Info::new(ID, "City ESP", Category::Render, "Shows the block to mine around an enemy's hole.")
        .setting(Setting::float("range", "Target range", 8.0, 2.0, 16.0, 0.5).unit(" m"))
        .setting(Setting::color("color", "Colour", 0xff5d6cff))
        .setting(Setting::bool("through_walls", "Through walls", true))
        .setting(Setting::bool("mobs", "Hostile mobs too", false))
}

pub fn draw(r: &Registry, block: Option<[i32; 3]>, scene: &mut Scene) {
    let Some(b) = block.filter(|_| r.is_on(ID)) else { return };
    let c = r.color(ID, "color");
    let walls = r.bool(ID, "through_walls");
    let min = [f64::from(b[0]), f64::from(b[1]), f64::from(b[2])];
    let max = [min[0] + 1.0, min[1] + 1.0, min[2] + 1.0];
    scene.add(Shape::Outline { min, max, color: argb(c, Some(0xff)), width: 2.0 }, walls);
    scene.add(Shape::Fill { min, max, color: argb(c, Some(60)) }, walls);
}
