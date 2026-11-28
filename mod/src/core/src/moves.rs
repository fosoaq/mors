//! Movement math the movement modules share, free of game types.

/// The game's yaw (degrees, 0 = +Z, 90 = -X) and a move vector `[left, forward]` (each -1..1) as
/// a horizontal direction `(x, z)`, its length that of the vector (at most 1).
pub fn heading(yaw: f32, input: [f32; 2]) -> (f64, f64) {
    let [left, forward] = input;
    let len = (left * left + forward * forward).sqrt();
    if len < 1e-4 {
        return (0.0, 0.0);
    }
    let scale = if len > 1.0 { 1.0 / len } else { 1.0 };
    let (left, forward) = (f64::from(left * scale), f64::from(forward * scale));
    let r = f64::from(yaw).to_radians();
    let (sin, cos) = r.sin_cos();
    (left * cos - forward * sin, forward * cos + left * sin)
}

/// A player's footprint: its box seen from above.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Footprint {
    pub min_x: f64,
    pub max_x: f64,
    pub min_z: f64,
    pub max_z: f64,
}

impl Footprint {
    pub fn around(x: f64, z: f64, half_width: f64) -> Footprint {
        Footprint { min_x: x - half_width, max_x: x + half_width, min_z: z - half_width, max_z: z + half_width }
    }
    /// Moved by `(dx, dz)`.
    pub fn moved(self, dx: f64, dz: f64) -> Footprint {
        Footprint { min_x: self.min_x + dx, max_x: self.max_x + dx, min_z: self.min_z + dz, max_z: self.max_z + dz }
    }
    /// Shrunk by `by` on every side, never below a point in the middle.
    pub fn shrunk(self, by: f64) -> Footprint {
        let cx = (self.min_x + self.max_x) / 2.0;
        let cz = (self.min_z + self.max_z) / 2.0;
        let hx = ((self.max_x - self.min_x) / 2.0 - by).max(0.0);
        let hz = ((self.max_z - self.min_z) / 2.0 - by).max(0.0);
        Footprint { min_x: cx - hx, max_x: cx + hx, min_z: cz - hz, max_z: cz + hz }
    }
    /// The block columns it covers.
    pub fn columns(self) -> impl Iterator<Item = (i32, i32)> {
        let (x0, x1) = (self.min_x.floor() as i32, (self.max_x - 1e-7).floor() as i32);
        let (z0, z1) = (self.min_z.floor() as i32, (self.max_z - 1e-7).floor() as i32);
        (x0..=x1.max(x0)).flat_map(move |x| (z0..=z1.max(z0)).map(move |z| (x, z)))
    }
}

/// What the movement modules remember between ticks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Memory {
    pub was_on_ground: bool,
    pub jump_was_held: bool,
    /// Ticks flown with Flight on (anti kick counts them).
    pub fly_ticks: u64,
    /// Flight gave the player creative flight: taken back when it ends.
    pub gave_flight: bool,
    /// Step's and Speed's attribute modifiers are on the player.
    pub step_modifier: bool,
    pub speed_modifier: bool,
    pub sneak_modifier: bool,
    pub reach_modifier: bool,
}

/// The jump's upward speed (`LivingEntity.getJumpPower` without boosts).
pub const JUMP: f64 = 0.42;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_follows_yaw() {
        let (x, z) = heading(0.0, [0.0, 1.0]);
        assert!(x.abs() < 1e-9 && (z - 1.0).abs() < 1e-9, "yaw 0 forward is +Z");
        let (x, z) = heading(90.0, [0.0, 1.0]);
        assert!((x + 1.0).abs() < 1e-9 && z.abs() < 1e-9, "yaw 90 forward is -X");
        let (x, z) = heading(0.0, [1.0, 0.0]);
        assert!((x - 1.0).abs() < 1e-9 && z.abs() < 1e-9, "left at yaw 0 is +X");
        let (x, z) = heading(0.0, [1.0, 1.0]);
        assert!(((x * x + z * z).sqrt() - 1.0).abs() < 1e-6, "diagonals are not faster");
        assert_eq!(heading(30.0, [0.0, 0.0]), (0.0, 0.0));
    }

    #[test]
    fn footprint_columns_and_shrink() {
        let f = Footprint::around(0.5, 0.5, 0.3);
        assert_eq!(f.columns().collect::<Vec<_>>(), vec![(0, 0)]);
        let f = Footprint::around(1.0, 0.5, 0.3);
        assert_eq!(f.columns().collect::<Vec<_>>(), vec![(0, 0), (1, 0)]);
        let s = Footprint::around(1.0, 0.5, 0.3).shrunk(0.5);
        assert_eq!((s.min_x, s.max_x), (1.0, 1.0));
    }
}
