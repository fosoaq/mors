//! Jump Circles: a ring of light spreads over the ground where a jump leaves it, and fades
//! (colour, radius, opacity, duration, other players). The ring is Mors' own shader
//! (`assets/mors/shaders/pipeline/ring.wgsl`), hidden by walls as the ground is.

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Look, Scene, Sprite, argb},
    setting::Setting,
};
use std::collections::HashMap;

pub const ID: &str = "jump_circles";

/// Circles kept at once; the oldest go first.
const MOST: usize = 48;
/// How far past the rim the ring's glow reaches, in radii (the shader's quad).
const REACH: f32 = 1.6;
/// Over the ground, so the ring doesn't flicker into it.
const LIFT: f64 = 0.015;

pub fn info() -> Info {
    Info::new(ID, "Jump Circles", Category::Render, "Leaves a ring of light where a jump starts.")
        .setting(Setting::color("color", "Colour", 0xff9a4dff))
        .setting(Setting::float("radius", "Radius", 1.2, 0.3, 4.0, 0.1).unit(" m"))
        .setting(Setting::int("opacity", "Opacity", 80, 5, 100).unit(" %"))
        .setting(Setting::float("duration", "Duration", 1.2, 0.25, 6.0, 0.05).unit(" s"))
        .setting(Setting::bool("others", "Other players", false).help("Their jumps leave rings too."))
}

/// A ring and when it started.
#[derive(Clone, Debug, PartialEq)]
pub struct Circle {
    pub at: [f64; 3],
    pub born_ms: u64,
}

/// One entity this tick: its id, whether it stands, its feet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footing {
    pub id: u32,
    pub on_ground: bool,
    pub feet: [f64; 3],
}

#[derive(Default)]
pub struct State {
    /// Where each one last stood.
    stood: HashMap<u32, [f64; 3]>,
    pub circles: Vec<Circle>,
}

impl State {
    /// A tick's footings: one that stood last tick and now rises has jumped from where it stood.
    pub fn tick(&mut self, seen: &[Footing], now_ms: u64, duration_ms: u64) {
        let mut stood = HashMap::with_capacity(seen.len());
        for f in seen {
            if f.on_ground {
                stood.insert(f.id, f.feet);
            } else if let Some(&from) = self.stood.get(&f.id)
                && rose(from, f.feet)
            {
                self.circles.push(Circle { at: from, born_ms: now_ms });
            }
        }
        self.stood = stood;
        self.circles.retain(|c| now_ms.saturating_sub(c.born_ms) < duration_ms);
        let extra = self.circles.len().saturating_sub(MOST);
        self.circles.drain(..extra);
    }

    pub fn clear(&mut self) {
        self.stood.clear();
        self.circles.clear();
    }
}

/// Up off the ground by a jump's first tick, not carried there (a teleport, a lift).
fn rose(from: [f64; 3], to: [f64; 3]) -> bool {
    let up = to[1] - from[1];
    let aside = ((to[0] - from[0]).powi(2) + (to[2] - from[2]).powi(2)).sqrt();
    up > 0.05 && up < 1.0 && aside < 1.5
}

/// How far a ring has spread (0..1) and how strong it is (0..1), `t` of its life gone.
pub fn shape(t: f64) -> (f64, f64) {
    let t = t.clamp(0.0, 1.0);
    // Out fast, settling at the full radius by 60 % of its life.
    let spread = 1.0 - (1.0 - (t / 0.6).min(1.0)).powi(4);
    // In over the first 6 %, then fading.
    let strength = (t / 0.06).min(1.0) * (1.0 - t).powf(1.4);
    (spread, strength)
}

pub fn draw(r: &Registry, state: &State, now_ms: u64, scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let duration = (r.float(ID, "duration") * 1000.0).max(1.0);
    let radius = r.float(ID, "radius");
    let opacity = r.int(ID, "opacity") as f64 / 100.0;
    let color = r.color(ID, "color");
    for c in &state.circles {
        let (spread, strength) = shape(now_ms.saturating_sub(c.born_ms) as f64 / duration);
        let a = (strength * opacity * 255.0).round() as u8;
        if a == 0 || spread <= 0.0 {
            continue;
        }
        let at = [c.at[0], c.at[1] + LIFT, c.at[2]];
        scene.sprites.push(
            Sprite::flat(Look::Ring, at, radius * spread * f64::from(REACH), argb(color, Some(a))).reaching(REACH),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(id: u32, on_ground: bool, y: f64) -> Footing {
        Footing { id, on_ground, feet: [1.0, y, 2.0] }
    }

    #[test]
    fn a_jump_leaves_a_ring_where_it_started() {
        let mut s = State::default();
        s.tick(&[at(1, true, 64.0)], 0, 1000);
        s.tick(&[at(1, false, 64.42)], 50, 1000);
        assert_eq!(s.circles, vec![Circle { at: [1.0, 64.0, 2.0], born_ms: 50 }]);
        // Still in the air: no second ring; walking off an edge (falling) leaves none.
        s.tick(&[at(1, false, 64.7)], 100, 1000);
        s.tick(&[at(2, true, 70.0)], 100, 1000);
        s.tick(&[at(2, false, 69.9)], 150, 1000);
        assert_eq!(s.circles.len(), 1);
        // Teleported up: no ring.
        s.tick(&[at(3, true, 64.0)], 150, 1000);
        s.tick(&[at(3, false, 80.0)], 200, 1000);
        assert_eq!(s.circles.len(), 1);
        s.tick(&[], 1100, 1000);
        assert!(s.circles.is_empty(), "gone after its duration");
    }

    #[test]
    fn rings_spread_then_fade() {
        assert_eq!(shape(0.0), (0.0, 0.0));
        let (spread, strength) = shape(0.6);
        assert!((spread - 1.0).abs() < 1e-9 && strength > 0.2);
        assert!(shape(0.3).0 > 0.9, "most of the way out by half its spreading");
        assert_eq!(shape(1.0).1, 0.0);
    }
}
