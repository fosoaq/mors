//! Breadcrumbs: a trail behind you (colour, max sections, section length, only while moving,
//! fades); one trail per dimension.

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape, argb},
    setting::Setting,
};
use std::collections::VecDeque;

pub const ID: &str = "breadcrumbs";

pub fn info() -> Info {
    Info::new(ID, "Breadcrumbs", Category::Render, "Leaves a trail where you walked.")
        .safe()
        .setting(Setting::color("color", "Colour", 0xff9a4dff))
        .setting(Setting::int("max", "Length", 1000, 50, 10000).unit("points"))
        .setting(Setting::float("spacing", "Spacing", 0.5, 0.1, 5.0, 0.1).unit(" m"))
        .setting(Setting::bool("fade", "Fade", true).help("Older parts fainter."))
        .setting(Setting::bool("walls", "Through walls", false))
}

/// The trail: points in the dimension it was walked in.
#[derive(Clone, Debug, Default)]
pub struct Trail {
    pub dim: String,
    pub points: VecDeque<[f64; 3]>,
}

impl Trail {
    /// The player is at `at` in `dim` this tick.
    pub fn step(&mut self, dim: &str, at: [f64; 3], spacing: f64, max: usize) {
        if self.dim != dim {
            self.dim = dim.to_owned();
            self.points.clear();
        }
        let far =
            self.points.back().is_none_or(|p| (0..3).map(|i| (p[i] - at[i]).powi(2)).sum::<f64>() >= spacing * spacing);
        if far {
            self.points.push_back(at);
        }
        while self.points.len() > max {
            self.points.pop_front();
        }
    }
}

pub fn draw(r: &Registry, trail: &Trail, scene: &mut Scene) {
    if !r.is_on(ID) || trail.points.len() < 2 {
        return;
    }
    let c = r.color(ID, "color");
    let fade = r.bool(ID, "fade");
    let walls = r.bool(ID, "walls");
    let n = trail.points.len();
    for (i, (a, b)) in trail.points.iter().zip(trail.points.iter().skip(1)).enumerate() {
        let alpha = if fade { (40.0 + 215.0 * (i as f64 / n as f64)) as u8 } else { 0xff };
        scene.add(Shape::Line { from: *a, to: *b, color: argb(c, Some(alpha)), width: 2.0 }, walls);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacing_length_and_dimension() {
        let mut t = Trail::default();
        t.step("overworld", [0.0, 64.0, 0.0], 0.5, 3);
        t.step("overworld", [0.1, 64.0, 0.0], 0.5, 3);
        assert_eq!(t.points.len(), 1, "too near to the last point");
        for x in 1..6 {
            t.step("overworld", [f64::from(x), 64.0, 0.0], 0.5, 3);
        }
        assert_eq!(t.points.len(), 3);
        t.step("the_nether", [0.0, 64.0, 0.0], 0.5, 3);
        assert_eq!(t.points.len(), 1);
    }
}
