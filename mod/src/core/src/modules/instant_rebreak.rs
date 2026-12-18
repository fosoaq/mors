//! Instant Rebreak: the last block you mined is broken again the moment something takes its place,
//! with the dig's finish alone (delay, only with a pickaxe, rotate, render). The server times a
//! dig from its start, so a finish long after it is taken at once.

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape, argb},
    setting::Setting,
};

pub const ID: &str = "instant_rebreak";

pub fn info() -> Info {
    Info::new(ID, "Instant Rebreak", Category::World, "Breaks a block again as soon as it is replaced.")
        .setting(Setting::int("delay", "Delay", 0, 0, 20).unit(" ticks"))
        .setting(Setting::bool("pickaxe", "Only with a pickaxe", true))
        .setting(Setting::bool("render", "Show the block", true))
        .setting(Setting::color("color", "Colour", 0xcc0000ff))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// The block whose dig the player started last.
    pub pos: Option<[i32; 3]>,
    /// Ticks to the next try.
    pub wait: u32,
}

/// The block it waits on, while it is there to break.
pub fn draw(r: &Registry, block: Option<[i32; 3]>, scene: &mut Scene) {
    let Some(b) = block.filter(|_| r.is_on(ID) && r.bool(ID, "render")) else { return };
    let c = r.color(ID, "color");
    let min = [f64::from(b[0]), f64::from(b[1]), f64::from(b[2])];
    let max = [min[0] + 1.0, min[1] + 1.0, min[2] + 1.0];
    scene.add(Shape::Outline { min, max, color: argb(c, Some(0xff)), width: 1.5 }, false);
    scene.add(Shape::Fill { min, max, color: argb(c, Some(25)) }, false);
}
