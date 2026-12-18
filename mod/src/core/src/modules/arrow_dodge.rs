//! Arrow Dodge: an arrow on its way to you is side-stepped (move speed, distance check, ground
//! check, all projectiles, simulation steps).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "arrow_dodge";

pub fn info() -> Info {
    Info::new(ID, "Arrow Dodge", Category::Combat, "Side-steps arrows flying at you.")
        .setting(Setting::float("speed", "Move speed", 0.5, 0.1, 2.0, 0.05).unit(" b/t"))
        .setting(
            Setting::float("distance", "Distance check", 0.5, 0.0, 3.0, 0.1)
                .unit(" m")
                .help("How near the box an arrow may pass and still count as a hit."),
        )
        .setting(Setting::bool("ground", "Ground check", true).help("Never steps where no ground is."))
        .setting(
            Setting::bool("all", "All projectiles", false).help("Snowballs, tridents, fireballs… not only arrows."),
        )
        .setting(Setting::int("steps", "Simulation steps", 40, 5, 200).unit(" ticks"))
}

/// A projectile in flight.
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    pub position: [f64; 3],
    pub velocity: [f64; 3],
}

/// The tick in which `shot`, falling as an arrow does, passes within `margin` of the box, if it
/// does within `steps` ticks.
pub fn hits(shot: Shot, min: [f64; 3], max: [f64; 3], margin: f64, steps: u32) -> Option<u32> {
    let (mut p, mut v) = (shot.position, shot.velocity);
    for t in 0..steps {
        // The tick's sweep, checked at a few points so a fast arrow can't jump the box.
        for k in 1..=4 {
            let f = f64::from(k) / 4.0;
            let q = [p[0] + v[0] * f, p[1] + v[1] * f, p[2] + v[2] * f];
            if (0..3).all(|a| q[a] >= min[a] - margin && q[a] <= max[a] + margin) {
                return Some(t);
            }
        }
        p = [p[0] + v[0], p[1] + v[1], p[2] + v[2]];
        v = [v[0] * 0.99, v[1] * 0.99 - 0.05, v[2] * 0.99];
        if p[1] < min[1] - 64.0 {
            break;
        }
    }
    None
}

/// The two sideways directions (unit, horizontal) across a shot's path, the one leading away
/// from its line first.
pub fn sides(shot: Shot, centre: [f64; 3]) -> [[f64; 2]; 2] {
    let (vx, vz) = (shot.velocity[0], shot.velocity[2]);
    let len = (vx * vx + vz * vz).sqrt();
    let (px, pz) = if len < 1e-6 { (1.0, 0.0) } else { (-vz / len, vx / len) };
    // Which side of the line the player already stands on.
    let (dx, dz) = (centre[0] - shot.position[0], centre[2] - shot.position[2]);
    if dx * px + dz * pz >= 0.0 { [[px, pz], [-px, -pz]] } else { [[-px, -pz], [px, pz]] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_at_the_box() {
        let shot = Shot { position: [0.5, 1.0, -10.0], velocity: [0.0, 0.0, 2.5] };
        assert!(hits(shot, [0.2, 0.0, 0.2], [0.8, 1.8, 0.8], 0.0, 40).is_some());
        let wide = Shot { position: [5.5, 1.0, -10.0], ..shot };
        assert!(hits(wide, [0.2, 0.0, 0.2], [0.8, 1.8, 0.8], 0.5, 40).is_none());
    }

    #[test]
    fn steps_away_from_the_line() {
        let shot = Shot { position: [0.0, 1.0, -10.0], velocity: [0.0, 0.0, 2.0] };
        let s = sides(shot, [0.3, 1.0, 0.0]);
        assert!(s[0][0] > 0.0, "already right of the line: further right");
    }
}
