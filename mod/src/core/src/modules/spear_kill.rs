//! Spear Kill: with a spear charging, the player lunges at the mob it looks at and back, fast enough that
//! the kinetic damage condition (a relative speed) is met, and the hit lands from far away. The
//! lunge is a run of velocities: out at the speed that takes `ceil(distance / max)` ticks, back the
//! same way, then still.

use crate::{
    module::{Category, Info},
    setting::Setting,
};
use std::collections::VecDeque;

pub const ID: &str = "spear_kill";

pub fn info() -> Info {
    Info::new(ID, "Spear Kill", Category::Combat, "Lunges at what you look at with a charged spear, from far away.")
        .setting(Setting::float("distance", "Distance", 50.0, 3.0, 200.0, 1.0).unit(" m"))
        .setting(
            Setting::float("speed", "Speed", 7.0, 2.0, 10.0, 0.5)
                .unit(" m/t")
                .help("The most blocks a tick the lunge moves."),
        )
        .setting(
            Setting::float("reach", "Reach", 3.0, 1.0, 6.0, 0.25)
                .unit(" m")
                .help("How far from the mob the lunge ends: inside the spear's damage window."),
        )
}

#[derive(Clone, Debug, Default)]
pub struct State {
    /// The velocities still to apply, one a tick.
    pub moves: VecDeque<[f64; 3]>,
}

/// The spear's phase from the ticks it has been used: `delay` is its delay, `damage_end` the tick its
/// damage window ends (the delay plus the damage condition's duration).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Charging: no damage yet.
    Waiting,
    /// The damage window is open.
    Active,
    /// The charge is spent.
    Spent,
}

pub fn phase(used: i32, delay: i32, damage_end: i32) -> Phase {
    if used < delay {
        Phase::Waiting
    } else if used < damage_end {
        Phase::Active
    } else {
        Phase::Spent
    }
}

/// The lunge over `distance` blocks along the unit `dir`: out, back, then still.
pub fn lunge(distance: f64, dir: [f64; 3], max_speed: f64) -> Vec<[f64; 3]> {
    let ticks = (distance / max_speed.max(0.1)).ceil().max(1.0) as usize;
    let v = distance / ticks as f64;
    let out = dir.map(|c| c * v);
    let back = out.map(|c| -c);
    let mut plan = vec![out; ticks];
    plan.extend(vec![back; ticks]);
    plan.push([0.0; 3]);
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lunge_goes_out_and_comes_back() {
        let plan = lunge(20.0, [1.0, 0.0, 0.0], 7.0);
        // 20 / 7 -> 3 ticks of 6.67 out, 3 back, one still.
        assert_eq!(plan.len(), 7);
        let sum: f64 = plan.iter().map(|v| v[0]).sum();
        assert!(sum.abs() < 1e-9, "it ends where it began");
        assert!((plan[0][0] - 20.0 / 3.0).abs() < 1e-9);
        assert_eq!(plan[6], [0.0; 3]);
        assert!(plan.iter().all(|v| v[0].abs() <= 7.0 + 1e-9));
    }

    #[test]
    fn a_short_lunge_still_takes_a_tick() {
        assert_eq!(lunge(1.0, [0.0, 0.0, 1.0], 7.0).len(), 3);
    }

    #[test]
    fn the_damage_window_has_phases() {
        assert_eq!(phase(3, 10, 40), Phase::Waiting);
        assert_eq!(phase(10, 10, 40), Phase::Active);
        assert_eq!(phase(39, 10, 40), Phase::Active);
        assert_eq!(phase(40, 10, 40), Phase::Spent);
    }
}
