//! New Chunks: chunks generated just now (no one was here before), told by liquids flowing in
//! them as they load — liquids only flow once, when a chunk is first made (colour, height, a
//! limit).

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape, argb},
    setting::Setting,
};
use std::collections::HashSet;

pub const ID: &str = "new_chunks";
const MAX: usize = 20_000;

pub fn info() -> Info {
    Info::new(ID, "New Chunks", Category::Render, "Marks chunks that were just generated, where no one has been.")
        .safe()
        .setting(Setting::color("color", "Colour", 0xff5d6cff))
        .setting(Setting::int("height", "Height", 0, -64, 64).help("Drawn this far above or below your feet."))
        .setting(Setting::int("range", "Range", 12, 2, 64).unit(" chunks"))
}

/// The new chunks found in the dimension the player is in.
#[derive(Clone, Debug, Default)]
pub struct Found {
    dim: String,
    pub chunks: HashSet<(i32, i32)>,
}

impl Found {
    /// A liquid flowed at block `x`, `z` of `dim`.
    pub fn flowed(&mut self, dim: &str, x: i32, z: i32) {
        if self.dim != dim {
            self.dim = dim.to_owned();
            self.chunks.clear();
        }
        if self.chunks.len() < MAX {
            self.chunks.insert((x >> 4, z >> 4));
        }
    }

    pub fn reset(&mut self) {
        self.chunks.clear();
    }

    pub fn in_dim(&self, dim: &str) -> bool {
        self.dim == dim
    }
}

/// Whether a fluid block state is a flowing one (`level` above 0).
pub fn flowing(name: &str, level: Option<&str>) -> bool {
    (name.ends_with("water") || name.ends_with("lava")) && level.is_some_and(|l| l != "0")
}

pub fn draw(r: &Registry, found: &Found, dim: &str, feet: [f64; 3], scene: &mut Scene) {
    if !r.is_on(ID) || !found.in_dim(dim) {
        return;
    }
    let c = r.color(ID, "color");
    let y = feet[1].floor() + r.int(ID, "height") as f64;
    let range = r.int(ID, "range") as i32;
    let (px, pz) = ((feet[0].floor() as i32) >> 4, (feet[2].floor() as i32) >> 4);
    for &(cx, cz) in &found.chunks {
        if (cx - px).abs() > range || (cz - pz).abs() > range {
            continue;
        }
        let min = [f64::from(cx * 16), y, f64::from(cz * 16)];
        let max = [min[0] + 16.0, y + 0.05, min[2] + 16.0];
        scene.add(Shape::Outline { min, max, color: argb(c, Some(0xff)), width: 1.5 }, true);
        scene.add(Shape::Fill { min, max, color: argb(c, Some(40)) }, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_by_dimension() {
        let mut f = Found::default();
        f.flowed("overworld", 17, -1);
        f.flowed("overworld", 20, -5);
        assert_eq!(f.chunks.len(), 1);
        assert!(f.chunks.contains(&(1, -1)));
        f.flowed("the_nether", 0, 0);
        assert_eq!(f.chunks.len(), 1);
        assert!(flowing("minecraft:water", Some("3")));
        assert!(!flowing("minecraft:water", Some("0")));
        assert!(!flowing("minecraft:stone", None));
    }
}
