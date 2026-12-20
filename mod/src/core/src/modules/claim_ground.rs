//! The height of the ground under claim borders: what Claim ESP's fence and ground lines stand on.
//! The game side scans the loaded chunks, and what was seen is kept, so a border keeps its shape
//! after its chunks are unloaded and follows the ground when it changes.

use std::collections::BTreeMap;

/// One chunk side of a border, in chunks: along x (at `z = line`) or along z (at `x = line`), from
/// `at` to `at + 1` along it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Edge {
    pub along_x: bool,
    pub line: i32,
    pub at: i32,
}

impl Edge {
    /// The two block columns at point `i` (0 to 15) of the side, one in each chunk it parts.
    pub fn columns(self, i: i32) -> [(i32, i32); 2] {
        let (across, along) = (self.line * 16, self.at * 16 + i);
        [across - 1, across].map(|a| if self.along_x { (along, a) } else { (a, along) })
    }

    /// How far the player at `(x, z)` is from the side, in blocks, level with the ground.
    pub fn distance(self, x: f64, z: f64) -> f64 {
        let (along, across) = if self.along_x { (x, z) } else { (z, x) };
        let from = f64::from(self.at) * 16.0;
        (along - along.clamp(from, from + 16.0)).hypot(across - f64::from(self.line) * 16.0)
    }
}

/// The top of the ground at each of a side's 16 block columns.
pub type Profile = [i16; 16];

/// Sides remembered at most: far more than the land a player may hold has.
const MAX_EDGES: usize = 4000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ground {
    map: BTreeMap<String, BTreeMap<Edge, Profile>>,
    /// Changed since it was last saved.
    pub dirty: bool,
}

impl Ground {
    pub fn get(&self, dim: &str, edge: Edge) -> Option<Profile> {
        self.map.get(dim)?.get(&edge).copied()
    }

    fn len(&self) -> usize {
        self.map.values().map(BTreeMap::len).sum()
    }

    pub fn see(&mut self, dim: &str, edge: Edge, profile: Profile) {
        if self.get(dim, edge) == Some(profile) {
            return;
        }
        // Full: start over rather than grow without end; what is near is scanned again at once.
        if self.get(dim, edge).is_none() && self.len() >= MAX_EDGES {
            self.map.clear();
        }
        self.map.entry(dim.to_owned()).or_default().insert(edge, profile);
        self.dirty = true;
    }

    /// As its file: a line per side.
    pub fn format(&self) -> String {
        let mut out = String::new();
        for (dim, edges) in &self.map {
            for (e, p) in edges {
                let axis = if e.along_x { "x" } else { "z" };
                out.push_str(&format!("{dim} {axis} {} {}", e.line, e.at));
                for h in p {
                    out.push_str(&format!(" {h}"));
                }
                out.push('\n');
            }
        }
        out
    }

    /// Lines that don't read are left out.
    pub fn parse(text: &str) -> Ground {
        let mut ground = Ground::default();
        for line in text.lines() {
            let mut words = line.split_whitespace();
            let (Some(dim), Some(axis @ ("x" | "z")), Some(Ok(line)), Some(Ok(at))) =
                (words.next(), words.next(), words.next().map(str::parse), words.next().map(str::parse))
            else {
                continue;
            };
            let heights: Vec<i16> = words.map_while(|w| w.parse().ok()).collect();
            let Ok(profile) = Profile::try_from(heights) else { continue };
            if ground.len() < MAX_EDGES {
                ground.map.entry(dim.to_owned()).or_default().insert(Edge { along_x: axis == "x", line, at }, profile);
            }
        }
        ground
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_side_has_a_column_each_way() {
        let e = Edge { along_x: true, line: 2, at: -1 };
        assert_eq!(e.columns(0), [(-16, 31), (-16, 32)]);
        let e = Edge { along_x: false, line: 0, at: 1 };
        assert_eq!(e.columns(15), [(-1, 31), (0, 31)]);
        assert_eq!(e.distance(3.0, 20.0), 3.0);
    }

    #[test]
    fn the_file_keeps_the_heights() {
        let mut g = Ground::default();
        let e = Edge { along_x: false, line: -3, at: 7 };
        g.see("minecraft:overworld", e, [64; 16]);
        assert!(g.dirty);
        g.dirty = false;
        g.see("minecraft:overworld", e, [64; 16]);
        assert!(!g.dirty, "the same again is no change");
        let again = Ground::parse(&g.format());
        assert_eq!(again.get("minecraft:overworld", e), Some([64; 16]));
        assert_eq!(Ground::parse("d x 0 0 1 2\nnonsense\nd q 0 0"), Ground::default());
    }
}
