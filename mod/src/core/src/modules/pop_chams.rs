//! Pop Chams: when a totem pops, a ghost of the player's body stays where they stood and drifts
//! up as it fades. A body of boxes in a standing pose, turned the way the player faced, through
//! walls if asked.

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape, argb, box_faces},
    setting::Setting,
};

pub const ID: &str = "pop_chams";

/// Ghosts kept at once.
const MOST: usize = 12;

pub fn info() -> Info {
    Info::new(ID, "Pop Chams", Category::Render, "Leaves a fading ghost of a player who popped a totem.")
        .setting(Setting::color("color", "Colour", 0xa56bffff))
        .setting(Setting::float("duration", "Duration", 2.0, 0.5, 6.0, 0.1).unit(" s"))
        .setting(
            Setting::float("rise", "Rise", 0.8, 0.0, 3.0, 0.05)
                .unit(" blocks")
                .help("How far the ghost drifts up as it fades."),
        )
        .setting(Setting::bool("outline", "Outline", true))
        .setting(Setting::bool("through_walls", "Through walls", true))
        .setting(Setting::bool("own", "Your own pops", true))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ghost {
    pub feet: [f64; 3],
    /// Degrees; 0 faces south, 90 west.
    pub yaw: f32,
    pub born_ms: u64,
}

#[derive(Default)]
pub struct State {
    pub ghosts: Vec<Ghost>,
}

impl State {
    pub fn popped(&mut self, feet: [f64; 3], yaw: f32, now_ms: u64) {
        self.ghosts.push(Ghost { feet, yaw, born_ms: now_ms });
        let extra = self.ghosts.len().saturating_sub(MOST);
        self.ghosts.drain(..extra);
    }

    pub fn tick(&mut self, now_ms: u64, duration_ms: u64) {
        self.ghosts.retain(|g| now_ms.saturating_sub(g.born_ms) < duration_ms);
    }
}

/// The body's boxes in texels, x to the left, z forward, feet at 0: (min, max).
const BODY: [([f64; 3], [f64; 3]); 6] = [
    ([-4.0, 24.0, -4.0], [4.0, 32.0, 4.0]),
    ([-4.0, 12.0, -2.0], [4.0, 24.0, 2.0]),
    ([4.0, 12.0, -2.0], [8.0, 24.0, 2.0]),
    ([-8.0, 12.0, -2.0], [-4.0, 24.0, 2.0]),
    ([0.0, 0.0, -2.0], [4.0, 12.0, 2.0]),
    ([-4.0, 0.0, -2.0], [0.0, 12.0, 2.0]),
];

/// A point of the body's frame (blocks) in the world, for a body at `feet` turned `yaw` degrees.
pub fn place(feet: [f64; 3], yaw: f32, local: [f64; 3]) -> [f64; 3] {
    let (s, c) = f64::from(yaw).to_radians().sin_cos();
    [feet[0] + local[0] * c - local[2] * s, feet[1] + local[1], feet[2] + local[0] * s + local[2] * c]
}

/// Every face of the body (4 corners each), grown by `grow` blocks.
pub fn faces(feet: [f64; 3], yaw: f32, grow: f64) -> Vec<[[f64; 3]; 4]> {
    let mut out = Vec::with_capacity(36);
    for (lo, hi) in BODY {
        let min = [lo[0] / 16.0 - grow, lo[1] / 16.0 - grow, lo[2] / 16.0 - grow];
        let max = [hi[0] / 16.0 + grow, hi[1] / 16.0 + grow, hi[2] / 16.0 + grow];
        for quad in box_faces(min, max) {
            out.push(quad.map(|p| place(feet, yaw, p)));
        }
    }
    out
}

pub fn draw(r: &Registry, state: &State, now_ms: u64, scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let duration = (r.float(ID, "duration") * 1000.0).max(1.0);
    let rise = r.float(ID, "rise");
    let color = r.color(ID, "color");
    let (outline, walls) = (r.bool(ID, "outline"), r.bool(ID, "through_walls"));
    for g in &state.ghosts {
        let t = (now_ms.saturating_sub(g.born_ms) as f64 / duration).clamp(0.0, 1.0);
        let fade = (1.0 - t).powf(1.4);
        let feet = [g.feet[0], g.feet[1] + rise * (1.0 - (1.0 - t).powi(2)), g.feet[2]];
        let fill = argb(color, Some((fade * 110.0) as u8));
        for corners in faces(feet, g.yaw, 0.0) {
            scene.add(Shape::Quad { corners, color: fill }, walls);
        }
        if outline {
            let edge = argb(color, Some((fade * 255.0) as u8));
            for (lo, hi) in BODY {
                // The edges of a turned box: its four bottom and top corners joined.
                let box_pts = |y: f64| {
                    [[lo[0], y, lo[2]], [hi[0], y, lo[2]], [hi[0], y, hi[2]], [lo[0], y, hi[2]]]
                        .map(|p| place(feet, g.yaw, [p[0] / 16.0, p[1] / 16.0, p[2] / 16.0]))
                };
                let (bottom, top) = (box_pts(lo[1]), box_pts(hi[1]));
                for i in 0..4 {
                    scene.add(Shape::Line { from: bottom[i], to: bottom[(i + 1) % 4], color: edge, width: 1.5 }, walls);
                    scene.add(Shape::Line { from: top[i], to: top[(i + 1) % 4], color: edge, width: 1.5 }, walls);
                    scene.add(Shape::Line { from: bottom[i], to: top[i], color: edge, width: 1.5 }, walls);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn turning_moves_forward_to_the_right_side() {
        // Facing west (yaw 90), the way ahead is -x; the left hand is south (+z).
        let ahead = place([0.0; 3], 90.0, [0.0, 0.0, 1.0]);
        assert!((ahead[0] + 1.0).abs() < 1e-9 && ahead[2].abs() < 1e-9);
        let left = place([0.0; 3], 90.0, [1.0, 0.0, 0.0]);
        assert!(left[0].abs() < 1e-9 && (left[2] - 1.0).abs() < 1e-9);
    }
    #[test]
    fn a_body_has_36_faces() {
        assert_eq!(faces([0.0; 3], 0.0, 0.0).len(), 36);
    }
    #[test]
    fn the_oldest_ghosts_go_first() {
        let mut s = State::default();
        for i in 0..20 {
            s.popped([0.0; 3], 0.0, i);
        }
        assert_eq!(s.ghosts.len(), MOST);
        assert_eq!(s.ghosts[0].born_ms, 8);
    }
}
