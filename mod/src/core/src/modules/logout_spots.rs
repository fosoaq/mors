//! Logout Spots: where players left the server, as boxes with their names (box, name, health,
//! time ago, colours); a spot goes when the player comes back.

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Label, Scene, Shape, argb},
    setting::Setting,
};
use std::collections::HashMap;

pub const ID: &str = "logout_spots";

pub fn info() -> Info {
    Info::new(ID, "Logout Spots", Category::Render, "Marks where players logged out.")
        .safe()
        .setting(Setting::color("color", "Colour", 0xff9a3cff))
        .setting(Setting::bool("notify", "Notify", true).help("A line in chat when someone logs out near you."))
        .setting(Setting::int("fill", "Fill", 30, 0, 255))
}

/// A player in sight this tick.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub uuid: u128,
    pub name: String,
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub health: f32,
}

/// A logout spot.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub player: Seen,
    pub dim: String,
    pub at_ms: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Spots {
    last: HashMap<u128, Seen>,
    pub spots: Vec<Spot>,
}

impl Spots {
    /// One tick: `seen` in `dim`, `listed` says who is still on the player list. The names of
    /// players who just logged out near the player.
    pub fn step(&mut self, dim: &str, seen: &[Seen], listed: impl Fn(u128) -> bool, now_ms: u64) -> Vec<String> {
        let mut gone = Vec::new();
        for (uuid, p) in &self.last {
            if !seen.iter().any(|s| s.uuid == *uuid) && !listed(*uuid) {
                gone.push(p.name.clone());
                self.spots.retain(|s| s.player.uuid != *uuid);
                self.spots.push(Spot { player: p.clone(), dim: dim.to_owned(), at_ms: now_ms });
            }
        }
        self.spots.retain(|s| !listed(s.player.uuid) && !seen.iter().any(|p| p.uuid == s.player.uuid));
        self.last = seen.iter().map(|s| (s.uuid, s.clone())).collect();
        gone
    }

    /// A new world or server: nothing seen yet, the spots of the last one kept apart by dimension.
    pub fn reset(&mut self) {
        self.last.clear();
        self.spots.clear();
    }
}

fn ago(ms: u64) -> String {
    let s = ms / 1000;
    if s < 60 {
        format!("{s}s")
    } else if s < 3600 {
        format!("{}m", s / 60)
    } else {
        format!("{}h", s / 3600)
    }
}

pub fn draw(r: &Registry, spots: &Spots, dim: &str, now_ms: u64, scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let c = r.color(ID, "color");
    let fill = r.int(ID, "fill").clamp(0, 255) as u8;
    for s in spots.spots.iter().filter(|s| s.dim == dim) {
        let p = &s.player;
        scene.add(Shape::Outline { min: p.min, max: p.max, color: argb(c, Some(0xff)), width: 1.5 }, true);
        if fill > 0 {
            scene.add(Shape::Fill { min: p.min, max: p.max, color: argb(c, Some(fill)) }, true);
        }
        let top = [(p.min[0] + p.max[0]) / 2.0, p.max[1] + 0.4, (p.min[2] + p.max[2]) / 2.0];
        let text = format!("{} · {:.0}♥ · {} ago", p.name, p.health / 2.0, ago(now_ms.saturating_sub(s.at_ms)));
        scene.labels.push(Label { at: top, lines: vec![(text, argb(c, Some(0xff)))], background: true, scale: 1.0 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(uuid: u128) -> Seen {
        Seen { uuid, name: format!("p{uuid}"), min: [0.0; 3], max: [0.6, 1.8, 0.6], health: 20.0 }
    }

    #[test]
    fn logout_then_back() {
        let mut s = Spots::default();
        assert!(s.step("o", &[seen(1), seen(2)], |_| true, 0).is_empty());
        // 2 walked away (still listed): no spot; 1 left the server.
        let gone = s.step("o", &[], |u| u == 2, 1000);
        assert_eq!(gone, vec!["p1".to_string()]);
        assert_eq!(s.spots.len(), 1);
        // Back on the list: the spot goes.
        s.step("o", &[], |_| true, 2000);
        assert!(s.spots.is_empty());
        assert_eq!(ago(61_000), "1m");
    }
}
