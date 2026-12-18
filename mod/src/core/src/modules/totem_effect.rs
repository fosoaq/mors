//! Totem Effect: a totem that pops (yours or another player's) sends a shockwave over the ground
//! and a soul of light spiralling up out of the body; the light is Mors' own shaders (ring, glow,
//! spark).

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Look, Scene, Sprite, argb},
    setting::Setting,
};
use std::f64::consts::TAU;

pub const ID: &str = "totem_effect";

/// Pops kept at once; the oldest go first.
const MOST: usize = 16;
/// Lights in the soul's spiral.
const MOTES: usize = 14;

pub fn info() -> Info {
    Info::new(ID, "Totem Effect", Category::Render, "A popped totem sends a shockwave and a soul of light up.")
        .setting(Setting::choice("style", "Style", &["Both", "Shockwave", "Soul"], "Both"))
        .setting(Setting::color("color", "Colour", 0xffd54aff))
        .setting(Setting::color("second", "Second colour", 0x6cff8aff).help("The soul turns into it as it rises."))
        .setting(Setting::float("size", "Size", 1.0, 0.3, 3.0, 0.05).unit("×"))
        .setting(Setting::float("duration", "Duration", 1.6, 0.4, 5.0, 0.05).unit(" s"))
        .setting(Setting::bool("own", "Your own pops", true))
}

/// A pop: where the body stood (its feet), how tall, and when.
#[derive(Clone, Debug, PartialEq)]
pub struct Pop {
    pub feet: [f64; 3],
    pub height: f64,
    pub born_ms: u64,
}

#[derive(Default)]
pub struct State {
    pub pops: Vec<Pop>,
}

impl State {
    pub fn popped(&mut self, feet: [f64; 3], height: f64, now_ms: u64) {
        self.pops.push(Pop { feet, height, born_ms: now_ms });
        let extra = self.pops.len().saturating_sub(MOST);
        self.pops.drain(..extra);
    }

    pub fn tick(&mut self, now_ms: u64, duration_ms: u64) {
        self.pops.retain(|p| now_ms.saturating_sub(p.born_ms) < duration_ms);
    }
}

/// Each channel of two RGBA colours mixed, `t` toward `b`.
fn mix(a: u32, b: u32, t: f64) -> u32 {
    let t = t.clamp(0.0, 1.0);
    (0..4).fold(0, |out, i| {
        let s = i * 8;
        let (x, y) = ((a >> s & 0xff) as f64, (b >> s & 0xff) as f64);
        out | ((x + (y - x) * t).round() as u32) << s
    })
}

fn ease_out(t: f64) -> f64 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

pub fn draw(r: &Registry, state: &State, eye: [f64; 3], now_ms: u64, scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let duration = (r.float(ID, "duration") * 1000.0).max(1.0);
    let size = r.float(ID, "size");
    let style = r.choice(ID, "style");
    let (first, second) = (r.color(ID, "color"), r.color(ID, "second"));
    for p in &state.pops {
        let t = now_ms.saturating_sub(p.born_ms) as f64 / duration;
        if style != "Soul" {
            // Two waves, the second a little behind and wider.
            for (delay, wide) in [(0.0, 1.0), (0.12, 1.35)] {
                let w = ((t - delay) / 0.7).clamp(0.0, 1.0);
                if w <= 0.0 || w >= 1.0 {
                    continue;
                }
                let radius = 2.6 * size * wide * ease_out(w);
                let a = ((1.0 - w).powf(1.3) * 230.0) as u8;
                let at = [p.feet[0], p.feet[1] + 0.02, p.feet[2]];
                scene.sprites.push(
                    Sprite::flat(Look::Ring, at, radius * 1.6, argb(mix(first, second, w * 0.5), Some(a)))
                        .reaching(1.6),
                );
            }
        }
        if style != "Shockwave" {
            // The soul: lights on a widening spiral from the chest up past the head.
            let fade = (t / 0.08).min(1.0) * (1.0 - t).powf(1.2);
            for i in 0..MOTES {
                let k = i as f64 / MOTES as f64;
                let rise = ease_out(t) * (1.2 + k * 1.4) * size;
                let turn = k * TAU * 1.5 + t * TAU * 0.8;
                let radius = (0.25 + 0.5 * t) * size * (1.0 - 0.4 * k);
                let at = [
                    p.feet[0] + turn.cos() * radius,
                    p.feet[1] + p.height * 0.55 + rise,
                    p.feet[2] + turn.sin() * radius,
                ];
                let color = mix(first, second, t * 0.8 + k * 0.2);
                let a = (fade * (1.0 - 0.5 * k) * 255.0) as u8;
                let half = 0.16 * size * (1.0 - 0.45 * k);
                scene.sprites.push(Sprite::facing(Look::Glow, eye, at, half * 2.4, argb(color, Some(a / 2))));
                scene.sprites.push(Sprite::facing(Look::Spark, eye, at, half, argb(color, Some(a))));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pop_waves_then_rises_then_goes() {
        let mut r = Registry::new(vec![info()]);
        r.set_on(0, true);
        let mut s = State::default();
        s.popped([0.0, 64.0, 0.0], 1.8, 0);
        let mut scene = Scene::default();
        draw(&r, &s, [5.0, 65.0, 0.0], 300, &mut scene);
        assert_eq!(scene.sprites.iter().filter(|x| x.look == Look::Ring).count(), 2, "both waves out");
        assert_eq!(scene.sprites.iter().filter(|x| x.look == Look::Spark).count(), MOTES);
        s.tick(2000, 1600);
        assert!(s.pops.is_empty());
        for _ in 0..20 {
            s.popped([0.0; 3], 1.8, 0);
        }
        assert_eq!(s.pops.len(), MOST);
        assert_eq!(mix(0x000000ff, 0xff0000ff, 0.5), 0x800000ff);
    }
}
