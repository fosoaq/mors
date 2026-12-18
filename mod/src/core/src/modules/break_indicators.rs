//! Break Indicators: the blocks others are breaking, filled as far as they got (colours from start
//! to end, the player's own too).

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape, argb},
    setting::Setting,
};
use std::collections::HashMap;

pub const ID: &str = "break_indicators";

pub fn info() -> Info {
    Info::new(ID, "Break Indicators", Category::Render, "Shows how far blocks being broken are.")
        .setting(Setting::color("start", "Start colour", 0x55ff5560))
        .setting(Setting::color("end", "End colour", 0xff555590))
        .setting(Setting::bool("outline", "Outline", true))
}

/// The breaks the server reports: breaker id → (block, stage 0..=9, last update ms).
#[derive(Default)]
pub struct State {
    pub breaks: HashMap<i32, ([i32; 3], u8, u64)>,
}

impl State {
    /// A `BlockDestruction` packet: a stage over 9 ends the break.
    pub fn update(&mut self, id: i32, pos: [i32; 3], progress: u8, now_ms: u64) {
        if progress > 9 {
            self.breaks.remove(&id);
        } else {
            self.breaks.insert(id, (pos, progress, now_ms));
        }
    }

    /// Breaks not updated for 20 s are forgotten (vanilla's own timeout is 400 ticks).
    pub fn expire(&mut self, now_ms: u64) {
        self.breaks.retain(|_, b| now_ms.saturating_sub(b.2) < 20_000);
    }
}

/// The colour between `start` and `end` (RGBA) at `t` 0..=1.
pub fn mix(start: u32, end: u32, t: f64) -> u32 {
    let c = |shift: u32| {
        let (a, b) = (f64::from((start >> shift) & 0xff), f64::from((end >> shift) & 0xff));
        ((a + (b - a) * t.clamp(0.0, 1.0)).round() as u32) << shift
    };
    c(24) | c(16) | c(8) | c(0)
}

pub fn draw(r: &Registry, state: &State, scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let (start, end, outline) = (r.color(ID, "start"), r.color(ID, "end"), r.bool(ID, "outline"));
    for &(p, stage, _) in state.breaks.values() {
        let t = (f64::from(stage) + 1.0) / 10.0;
        let c = mix(start, end, t);
        let half = 0.5 * t;
        let mid = [f64::from(p[0]) + 0.5, f64::from(p[1]) + 0.5, f64::from(p[2]) + 0.5];
        let (min, max) = ([mid[0] - half, mid[1] - half, mid[2] - half], [mid[0] + half, mid[1] + half, mid[2] + half]);
        scene.add(Shape::Fill { min, max, color: argb(c, None) }, false);
        if outline {
            let whole = (
                [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])],
                [f64::from(p[0]) + 1.0, f64::from(p[1]) + 1.0, f64::from(p[2]) + 1.0],
            );
            scene.add(Shape::Outline { min: whole.0, max: whole.1, color: argb(c, Some(0xff)), width: 1.5 }, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breaks_come_and_go() {
        let mut s = State::default();
        s.update(5, [1, 2, 3], 4, 0);
        assert_eq!(s.breaks[&5].1, 4);
        s.update(5, [1, 2, 3], 255, 10);
        assert!(s.breaks.is_empty());
        s.update(6, [0, 0, 0], 1, 0);
        s.expire(30_000);
        assert!(s.breaks.is_empty());
    }

    #[test]
    fn mixes() {
        assert_eq!(mix(0x000000ff, 0xff0000ff, 1.0), 0xff0000ff);
        assert_eq!(mix(0x000000ff, 0xff0000ff, 0.0), 0x000000ff);
    }
}
