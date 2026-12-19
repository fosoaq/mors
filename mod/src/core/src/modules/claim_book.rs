//! What Claim ESP remembers of the player's own land: the areas `/claims` lists (their bounds and how
//! many chunks each has) and, chunk by chunk, what `/claims map` has shown there. From the two follow
//! the chunks that are surely the player's, the ones that are surely not, and the areas whose shape is
//! not known yet.

use std::collections::{BTreeMap, BTreeSet};

pub type Chunk = (i32, i32);

/// How far from 0 the world reaches, in chunks.
const EDGE: i32 = 1_875_000;
/// More chunks than any player holds: a longer list is not believed, so that a server cannot fill
/// the memory with one line.
const MAX_CHUNKS: usize = 10_000;

/// A chunk the world has.
pub fn in_world((x, z): Chunk) -> bool {
    (-EDGE..=EDGE).contains(&x) && (-EDGE..=EDGE).contains(&z)
}

/// One line of `/claims`: chunks of the player's touching side by side, by their bounds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Area {
    pub dim: String,
    /// The chunks at the north-west and south-east corners of the bounds.
    pub min: Chunk,
    pub max: Chunk,
    pub chunks: usize,
}

impl Area {
    fn holds(&self, (x, z): Chunk) -> bool {
        (self.min.0..=self.max.0).contains(&x) && (self.min.1..=self.max.1).contains(&z)
    }

    /// The bounds' width and depth, in chunks; only for bounds within the world.
    fn sides(&self) -> (usize, usize) {
        let side = |a: i32, b: i32| usize::try_from(b - a + 1).unwrap_or(0);
        (side(self.min.0, self.max.0), side(self.min.1, self.max.1))
    }

    /// Bounds in the world that so many chunks touching side by side could have.
    pub fn is_possible(&self) -> bool {
        if !in_world(self.min) || !in_world(self.max) || self.chunks > MAX_CHUNKS {
            return false;
        }
        let (w, d) = self.sides();
        w > 0 && d > 0 && w + d - 1 <= self.chunks && self.chunks <= w.saturating_mul(d)
    }

    /// Every chunk of the bounds is the area's: its shape is its bounds.
    fn is_rectangle(&self) -> bool {
        let (w, d) = self.sides();
        w.checked_mul(d) == Some(self.chunks)
    }
}

/// The player's land in one dimension, as far as it is known.
#[derive(Debug, Default, PartialEq)]
pub struct Land {
    pub own: BTreeSet<Chunk>,
    /// Areas whose shape is not fully known.
    pub unsure: Vec<Area>,
    /// Chunks the map showed as not the player's.
    free: BTreeSet<Chunk>,
    /// Boxes outside which no chunk is the player's, and whether each is fully known; none before
    /// `/claims` has answered.
    boxes: Option<Vec<(Area, bool)>>,
}

impl Land {
    /// The chunk is surely not the player's.
    pub fn is_not_own(&self, c: Chunk) -> bool {
        !self.own.contains(&c)
            && (self.free.contains(&c)
                || self.boxes.as_ref().is_some_and(|b| b.iter().all(|(a, known)| *known || !a.holds(c))))
    }
}

/// Chunks touching side by side, as `/claims` groups them.
fn areas_of(dim: &str, chunks: &BTreeSet<Chunk>) -> Vec<(Area, Vec<Chunk>)> {
    let mut left = chunks.clone();
    let mut out = Vec::new();
    while let Some(start) = left.pop_first() {
        let mut members = vec![start];
        let mut area = Area { dim: dim.to_owned(), min: start, max: start, chunks: 0 };
        let mut i = 0;
        while let Some(&(x, z)) = members.get(i) {
            i += 1;
            area.min = (area.min.0.min(x), area.min.1.min(z));
            area.max = (area.max.0.max(x), area.max.1.max(z));
            for n in [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)] {
                if left.remove(&n) {
                    members.push(n);
                }
            }
        }
        area.chunks = members.len();
        out.push((area, members));
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book {
    areas: Vec<Area>,
    /// `/claims` has answered at least once, so `areas` is all of the land.
    listed: bool,
    /// What the map showed: by dimension and chunk, whether it was the player's.
    seen: BTreeMap<String, BTreeMap<Chunk, bool>>,
    /// Changed since it was last saved.
    pub dirty: bool,
}

impl Book {
    fn in_a_box(&self, dim: &str, c: Chunk) -> bool {
        self.areas.iter().any(|a| a.dim == dim && a.holds(c))
    }

    /// The answer of `/claims`: all of the player's areas.
    pub fn list(&mut self, areas: Vec<Area>) {
        let total = areas.iter().try_fold(0_usize, |n, a| a.is_possible().then(|| n + a.chunks));
        if total.is_none_or(|n| n > MAX_CHUNKS) || (self.listed && areas == self.areas) {
            return;
        }
        // Where an area changed, what was free may be claimed now.
        let changed: Vec<Area> = areas.iter().filter(|a| !self.areas.contains(a)).cloned().collect();
        for (dim, chunks) in &mut self.seen {
            chunks.retain(|&c, own| {
                areas.iter().any(|a| a.dim == *dim && a.holds(c))
                    && (*own || !changed.iter().any(|a| a.dim == *dim && a.holds(c)))
            });
        }
        self.areas = areas;
        self.listed = true;
        self.dirty = true;
    }

    /// The map showed chunk `c` of `dim`: the player's or not.
    pub fn see(&mut self, dim: &str, c: Chunk, own: bool) {
        // Land that is not the player's matters only inside the bounds of their areas.
        if !own && self.listed && !self.in_a_box(dim, c) {
            self.dirty |= self.seen.get_mut(dim).is_some_and(|m| m.remove(&c).is_some());
            return;
        }
        if self.seen.get(dim).and_then(|m| m.get(&c)) != Some(&own) {
            self.seen.entry(dim.to_owned()).or_default().insert(c, own);
            self.dirty = true;
        }
    }

    pub fn land(&self, dim: &str) -> Land {
        let shown = |want: bool| -> BTreeSet<Chunk> {
            self.seen.get(dim).into_iter().flatten().filter(|&(_, &own)| own == want).map(|(&c, _)| c).collect()
        };
        let mut own = shown(true);
        let found = areas_of(dim, &own);
        let mut boxes = Vec::new();
        for a in self.areas.iter().filter(|a| a.dim == dim) {
            let rectangle = a.is_rectangle();
            if rectangle {
                for x in a.min.0..=a.max.0 {
                    own.extend((a.min.1..=a.max.1).map(|z| (x, z)));
                }
            }
            let known = rectangle || found.iter().any(|(f, _)| f == a);
            boxes.push((a.clone(), known));
        }
        Land {
            free: shown(false),
            unsure: boxes.iter().filter(|(_, known)| !known).map(|(a, _)| a.clone()).collect(),
            boxes: self.listed.then_some(boxes),
            own,
        }
    }

    /// The book as its file: a line per area and per chunk.
    pub fn format(&self) -> String {
        let mut out = String::new();
        if self.listed {
            out.push_str("listed\n");
        }
        for a in &self.areas {
            out.push_str(&format!("area {} {} {} {} {} {}\n", a.dim, a.min.0, a.min.1, a.max.0, a.max.1, a.chunks));
        }
        for (dim, chunks) in &self.seen {
            for (&(x, z), &own) in chunks {
                out.push_str(&format!("{} {dim} {x} {z}\n", if own { "own" } else { "free" }));
            }
        }
        out
    }

    /// Lines that don't read are left out.
    pub fn parse(text: &str) -> Book {
        let mut book = Book::default();
        for line in text.lines() {
            let words: Vec<&str> = line.split_whitespace().collect();
            let number = |i: usize| words.get(i).and_then(|w| w.parse::<i32>().ok());
            match words.as_slice() {
                ["listed"] => book.listed = true,
                ["area", dim, _, _, _, _, chunks] => {
                    let (Some(a), Some(b), Some(c), Some(d), Ok(chunks)) =
                        (number(2), number(3), number(4), number(5), chunks.parse())
                    else {
                        continue;
                    };
                    let area = Area { dim: (*dim).to_owned(), min: (a, b), max: (c, d), chunks };
                    let held: usize = book.areas.iter().map(|a| a.chunks).sum();
                    if area.is_possible() && held + area.chunks <= MAX_CHUNKS {
                        book.areas.push(area);
                    }
                }
                [what @ ("own" | "free"), dim, _, _] => {
                    let (Some(x), Some(z)) = (number(2), number(3)) else { continue };
                    if !in_world((x, z)) {
                        continue;
                    }
                    book.seen.entry((*dim).to_owned()).or_default().insert((x, z), *what == "own");
                }
                _ => {}
            }
        }
        book
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: &str = "minecraft:overworld";

    fn area(min: Chunk, max: Chunk, chunks: usize) -> Area {
        Area { dim: D.into(), min, max, chunks }
    }

    #[test]
    fn a_rectangle_is_known_from_the_list_alone() {
        let mut b = Book::default();
        b.list(vec![area((100, 100), (102, 101), 6)]);
        let land = b.land(D);
        assert_eq!(land.own.len(), 6);
        assert!(land.unsure.is_empty());
        assert!(land.is_not_own((99, 100)) && !land.is_not_own((100, 100)));
    }

    #[test]
    fn another_shape_is_unsure_until_the_map_has_shown_it() {
        let mut b = Book::default();
        // An L of three chunks in a 2 by 2 box.
        b.list(vec![area((0, 0), (1, 1), 3)]);
        let land = b.land(D);
        assert!(land.own.is_empty());
        assert_eq!(land.unsure.len(), 1);
        assert!(!land.is_not_own((1, 1)), "not told yet");
        assert!(land.is_not_own((2, 0)), "outside the bounds");
        for c in [(0, 0), (1, 0), (0, 1)] {
            b.see(D, c, true);
        }
        let land = b.land(D);
        assert!(land.unsure.is_empty());
        assert!(land.is_not_own((1, 1)));
    }

    #[test]
    fn a_new_list_forgets_what_is_no_longer_there() {
        let mut b = Book::default();
        b.list(vec![area((0, 0), (1, 1), 3), area((10, 10), (10, 10), 1)]);
        b.see(D, (10, 10), true);
        b.see(D, (1, 1), false);
        b.see(D, (50, 50), false);
        b.list(vec![area((0, 0), (1, 1), 4)]);
        let land = b.land(D);
        assert_eq!(land.own.len(), 4, "claimed where it was free, and the other area gone");
        assert!(!land.is_not_own((1, 1)));
        assert!(land.is_not_own((10, 10)));
    }

    #[test]
    fn a_list_no_server_could_mean_is_not_believed() {
        let mut b = Book::default();
        for a in [
            area((i32::MIN, i32::MIN), (i32::MAX, i32::MAX), 1),
            area((0, 0), (99_999, 99_999), 10_000_000_000),
            area((5, 5), (4, 4), 1),
            area((0, 0), (500, 0), 2),
        ] {
            b.list(vec![a]);
        }
        assert_eq!(b, Book::default());
        let text = "area d -2147483648 0 2147483647 0 1\nown d 2147483647 0\n";
        assert_eq!(Book::parse(text), Book::default());
    }

    #[test]
    fn the_file_keeps_it_all() {
        let mut b = Book::default();
        b.list(vec![area((-3123, -3090), (-3118, -3084), 35)]);
        b.see(D, (-3120, -3089), true);
        b.see(D, (-3118, -3090), false);
        let mut again = Book::parse(&b.format());
        again.dirty = true;
        assert_eq!(again, b);
        assert_eq!(Book::parse("area x y\nown d a b\nnonsense"), Book::default());
    }
}
