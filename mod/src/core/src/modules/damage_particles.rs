//! Damage Particles: the health a mob or player loses (or gains) floats up from it as a number
//! (scale, duration; heals in green).

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Label, Scene},
    setting::Setting,
};
use std::collections::HashMap;

pub const ID: &str = "damage_particles";

pub fn info() -> Info {
    Info::new(ID, "Damage Particles", Category::Render, "Shows the damage dealt as rising numbers.")
        .setting(Setting::float("duration", "Duration", 1.5, 0.3, 5.0, 0.1).unit(" s"))
        .setting(Setting::bool("heals", "Heals", true).help("Health gained, in green."))
        .setting(Setting::float("range", "Range", 32.0, 4.0, 128.0, 4.0).unit(" m"))
}

/// A number on its way up.
#[derive(Clone, Debug, PartialEq)]
pub struct Floater {
    pub at: [f64; 3],
    /// Negative: damage.
    pub amount: f32,
    pub born_ms: u64,
}

#[derive(Default)]
pub struct State {
    pub health: HashMap<u32, f32>,
    pub floaters: Vec<Floater>,
}

impl State {
    /// A tick's healths (id, health, the point over its head); `on`: numbers are made.
    pub fn tick(&mut self, seen: &[(u32, f32, [f64; 3])], on: bool, heals: bool, now_ms: u64, duration_ms: u64) {
        let mut next = HashMap::with_capacity(seen.len());
        for &(id, health, top) in seen {
            if on && let Some(&was) = self.health.get(&id) {
                let change = health - was;
                if change < -0.05 || (heals && change > 0.05) {
                    self.floaters.push(Floater { at: top, amount: change, born_ms: now_ms });
                }
            }
            next.insert(id, health);
        }
        self.health = next;
        self.floaters.retain(|f| now_ms.saturating_sub(f.born_ms) < duration_ms);
    }
}

/// The text and ARGB colour of a number.
pub fn text(amount: f32) -> (String, u32) {
    let shown = (amount.abs() * 10.0).round() / 10.0;
    if amount < 0.0 { (format!("-{shown}"), 0xFFFF5555) } else { (format!("+{shown}"), 0xFF55FF55) }
}

pub fn draw(r: &Registry, state: &State, eye: [f64; 3], now_ms: u64, scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let duration = (r.float(ID, "duration") * 1000.0).max(1.0);
    let range = r.float(ID, "range");
    for f in &state.floaters {
        let age = now_ms.saturating_sub(f.born_ms) as f64 / duration;
        let at = [f.at[0], f.at[1] + 0.3 + age * 0.8, f.at[2]];
        if (0..3).map(|a| (at[a] - eye[a]).powi(2)).sum::<f64>().sqrt() > range {
            continue;
        }
        let (t, c) = text(f.amount);
        let alpha = ((1.0 - age).clamp(0.0, 1.0) * 255.0) as u32;
        scene.labels.push(Label {
            at,
            lines: vec![(t, (alpha.max(16) << 24) | (c & 0x00FF_FFFF))],
            background: false,
            scale: 1.2,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_from_changes() {
        let mut s = State::default();
        s.tick(&[(1, 20.0, [0.0; 3])], true, true, 0, 1000);
        s.tick(&[(1, 14.5, [0.0; 3])], true, true, 50, 1000);
        assert_eq!(s.floaters.len(), 1);
        assert_eq!(text(s.floaters[0].amount), ("-5.5".to_string(), 0xFFFF5555));
        s.tick(&[(1, 16.0, [0.0; 3])], true, false, 100, 1000);
        assert_eq!(s.floaters.len(), 1, "heals off");
        s.tick(&[(1, 16.0, [0.0; 3])], true, true, 2000, 1000);
        assert!(s.floaters.is_empty(), "gone after the duration");
    }
}
