//! Hit Particles: every hit you land bursts into the game's own critical-hit sparks, more and
//! wider than the game's (amount, spread; the game's crit stars, the enchanted ones, or both).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "hit_particles";

pub fn info() -> Info {
    Info::new(ID, "Hit Particles", Category::Render, "Every hit you land bursts into sparks.")
        .setting(Setting::choice("kind", "Sparks", &["Critical", "Enchanted", "Both"], "Critical"))
        .setting(Setting::float("amount", "Amount", 1.0, 0.1, 5.0, 0.1).unit("×"))
        .setting(Setting::float("spread", "Spread", 1.0, 0.0, 2.0, 0.05).unit("×"))
}

/// One spark: its offset from the target's middle and its speed (blocks a tick).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spark {
    pub offset: [f64; 3],
    pub velocity: [f64; 3],
}

/// A small generator, so a burst needs no outside randomness (and tests repeat).
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Dice {
        Dice(seed ^ 0x9E37_79B9_7F4A_7C15 | 1)
    }

    /// -1..1.
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

/// A hit's sparks: about 16 × `amount` tries inside a ball, those in it kept, flying out at
/// `spread` and a little up; they start a quarter of the way out across the target.
pub fn burst(amount: f64, spread: f64, width: f64, height: f64, dice: &mut Dice) -> Vec<Spark> {
    let tries = (16.0 * amount.clamp(0.0, 10.0)).round() as usize;
    let mut out = Vec::with_capacity(tries);
    for _ in 0..tries {
        let v = [dice.next(), dice.next(), dice.next()];
        if v.iter().map(|x| x * x).sum::<f64>() > 1.0 {
            continue;
        }
        let v = v.map(|x| x * spread);
        out.push(Spark {
            offset: [v[0] * width / 4.0, v[1] * height / 4.0, v[2] * width / 4.0],
            velocity: [v[0], v[1] + 0.2, v[2]],
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_flies_out_from_the_middle() {
        let mut dice = Dice::new(42);
        let sparks = burst(1.0, 1.0, 0.6, 1.8, &mut dice);
        // About half the cube is ball: roughly 8 of 16.
        assert!((4..=14).contains(&sparks.len()), "{}", sparks.len());
        for s in &sparks {
            assert!(s.offset[0].abs() <= 0.15 && s.offset[1].abs() <= 0.45);
            assert!((s.velocity[1] - 0.2 - s.offset[1] * 4.0 / 1.8).abs() < 1e-9, "upward bias");
        }
        assert!(burst(3.0, 1.0, 0.6, 1.8, &mut dice).len() > sparks.len());
        assert!(burst(1.0, 0.0, 0.6, 1.8, &mut dice).iter().all(|s| s.offset == [0.0; 3]));
    }
}
