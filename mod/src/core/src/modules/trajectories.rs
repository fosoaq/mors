//! Trajectories: where a thrown or shot item will fly and land (items, the player's own speed,
//! colours, a box where it lands, the entity it would hit).

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape, argb},
    setting::Setting,
};

pub const ID: &str = "trajectories";

pub fn info() -> Info {
    Info::new(ID, "Trajectories", Category::Render, "Shows where your bow, pearl or potion will land.")
        .safe()
        .setting(Setting::color("color", "Colour", 0xff9a4dff))
        .setting(Setting::color("hit", "Hit colour", 0xff5d6cff).help("When it would hit an entity."))
        .setting(Setting::bool("own_speed", "Own speed", true).help("Adds your movement, as the game does."))
        .setting(Setting::bool("always", "Always", false).help("Also a bow not drawn (at full power)."))
}

/// How a kind of projectile flies: launch speed, the pitch it is thrown above the look, its gravity
/// and its drag per tick (`Projectile.shootFromRotation` and each one's `getDefaultGravity`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    pub speed: f64,
    pub pitch_offset: f32,
    pub gravity: f64,
    pub drag: f64,
}

/// The flight of the item held, `draw` ticks into using it (bows).
pub fn flight(item: &str, draw: Option<u32>, always: bool) -> Option<Flight> {
    let i = item.strip_prefix("minecraft:").unwrap_or(item);
    let arrow = |speed| Flight { speed, pitch_offset: 0.0, gravity: 0.05, drag: 0.99 };
    let thrown = |speed, gravity| Flight { speed, pitch_offset: 0.0, gravity, drag: 0.99 };
    Some(match i {
        "bow" => {
            let t = match draw {
                Some(t) => t as f64 / 20.0,
                None if always => 1.0,
                None => return None,
            };
            let power = ((t * t + t * 2.0) / 3.0).min(1.0);
            if power < 0.1 {
                return None;
            }
            arrow(power * 3.0)
        }
        "crossbow" => arrow(3.15),
        "trident" if draw.is_some() || always => arrow(2.5),
        "snowball" | "egg" | "ender_pearl" | "blue_egg" | "brown_egg" => thrown(1.5, 0.03),
        "wind_charge" => Flight { speed: 1.5, pitch_offset: 0.0, gravity: 0.0, drag: 1.0 },
        "splash_potion" | "lingering_potion" => Flight { speed: 0.5, pitch_offset: -20.0, gravity: 0.05, drag: 0.99 },
        "experience_bottle" => Flight { speed: 0.7, pitch_offset: -20.0, gravity: 0.07, drag: 0.99 },
        _ => return None,
    })
}

/// The start velocity for a look (`yaw`, `pitch` in the game's degrees) and the player's own.
pub fn launch(f: Flight, yaw: f32, pitch: f32, own: [f64; 3]) -> [f64; 3] {
    let (y, p) = (f64::from(yaw).to_radians(), f64::from(pitch + f.pitch_offset).to_radians());
    let dir = [-y.sin() * p.cos(), -p.sin(), y.cos() * p.cos()];
    [dir[0] * f.speed + own[0], dir[1] * f.speed + own[1], dir[2] * f.speed + own[2]]
}

/// Where it flies tick by tick until `stop(from, to)` says it hit something there (returning the
/// point), at most `steps` ticks. The points, and whether it ended on a hit.
pub fn path(
    start: [f64; 3],
    mut v: [f64; 3],
    f: Flight,
    steps: usize,
    mut stop: impl FnMut([f64; 3], [f64; 3]) -> Option<[f64; 3]>,
) -> (Vec<[f64; 3]>, bool) {
    let mut at = start;
    let mut points = vec![at];
    for _ in 0..steps {
        let next = [at[0] + v[0], at[1] + v[1], at[2] + v[2]];
        if let Some(hit) = stop(at, next) {
            points.push(hit);
            return (points, true);
        }
        at = next;
        points.push(at);
        v = [v[0] * f.drag, v[1] * f.drag - f.gravity, v[2] * f.drag];
    }
    (points, false)
}

pub fn draw(r: &Registry, points: &[[f64; 3]], entity_hit: bool, scene: &mut Scene) {
    if !r.is_on(ID) || points.len() < 2 {
        return;
    }
    let c = if entity_hit { r.color(ID, "hit") } else { r.color(ID, "color") };
    for (a, b) in points.iter().zip(points.iter().skip(1)) {
        scene.add(Shape::Line { from: *a, to: *b, color: argb(c, Some(0xff)), width: 2.0 }, false);
    }
    let end = points[points.len() - 1];
    let (min, max) = ([end[0] - 0.15, end[1] - 0.15, end[2] - 0.15], [end[0] + 0.15, end[1] + 0.15, end[2] + 0.15]);
    scene.add(Shape::Outline { min, max, color: argb(c, Some(0xff)), width: 2.0 }, true);
    scene.add(Shape::Fill { min, max, color: argb(c, Some(80)) }, true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flights_and_paths() {
        assert!(flight("minecraft:bow", None, false).is_none());
        let full = flight("minecraft:bow", Some(20), false).unwrap();
        assert!((full.speed - 3.0).abs() < 1e-9);
        assert!(flight("minecraft:bow", Some(1), false).is_none(), "barely drawn");
        let pearl = flight("minecraft:ender_pearl", None, false).unwrap();
        let v = launch(pearl, 0.0, 0.0, [0.0; 3]);
        assert!((v[2] - 1.5).abs() < 1e-9 && v[0].abs() < 1e-9);
        // Falls onto the ground at y 60.
        let (pts, hit) = path([0.0, 64.0, 0.0], v, pearl, 200, |_, to| (to[1] < 60.0).then_some([to[0], 60.0, to[2]]));
        assert!(hit && pts.last().unwrap()[1] == 60.0 && pts.len() > 3);
    }
}
