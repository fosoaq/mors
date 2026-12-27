//! Where the menu's parts are: places kept from the nearest edge (dragging snaps them, see
//! `crate::snap`), and the row the panels stand in until they are moved.

use super::{FOOT, HEADER, PAD, ROW, TOP, W};
use crate::kit::Rect;

/// Between parts side by side, and between a part and the screen's edge.
pub const GAP: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Start,
    Middle,
    End,
}

const EDGES: [(Edge, &str); 3] = [(Edge::Start, "start"), (Edge::Middle, "middle"), (Edge::End, "end")];

/// Where the player put a part, across and down: how far from the edge (or the middle) it was
/// nearest to, so it keeps its corner when the window's size changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    edge: [Edge; 2],
    by: [f32; 2],
}

impl Place {
    pub fn of(r: Rect, screen: [f32; 2]) -> Place {
        let axis = |a: usize| {
            let free = screen[a] - r[a + 2];
            let ways = [(Edge::Start, r[a]), (Edge::End, free - r[a]), (Edge::Middle, r[a] - free / 2.0)];
            let mut best = ways[0];
            for w in ways {
                if w.1.abs() < best.1.abs() {
                    best = w;
                }
            }
            best
        };
        let (x, y) = (axis(0), axis(1));
        Place { edge: [x.0, y.0], by: [x.1, y.1] }
    }

    /// The same, but down it is kept from the top: a column, whose height is now one and now
    /// another, stays where its head was put.
    pub fn hung(r: Rect, screen: [f32; 2]) -> Place {
        let mut place = Place::of(r, screen);
        (place.edge[1], place.by[1]) = (Edge::Start, r[1]);
        place
    }

    /// The top left of a part of this size, on the screen whatever the screen's size is now.
    pub fn at(&self, size: [f32; 2], screen: [f32; 2]) -> [f32; 2] {
        let axis = |a: usize| {
            let free = screen[a] - size[a];
            let p = match self.edge[a] {
                Edge::Start => self.by[a],
                Edge::Middle => free / 2.0 + self.by[a],
                Edge::End => free - self.by[a],
            };
            p.min(free).max(0.0).round()
        };
        [axis(0), axis(1)]
    }

    pub fn show(&self) -> String {
        let name = |e: Edge| EDGES.iter().find(|(x, _)| *x == e).map_or("start", |(_, n)| n);
        format!("{} {:.1} {} {:.1}", name(self.edge[0]), self.by[0], name(self.edge[1]), self.by[1])
    }

    pub fn parse(words: &[&str]) -> Option<Place> {
        let [a, x, b, y] = words else { return None };
        let edge = |n: &str| EDGES.iter().find(|(_, m)| *m == n).map(|(e, _)| *e);
        let by = |n: &str| n.parse::<f32>().ok().filter(|n| n.is_finite());
        Some(Place { edge: [edge(a)?, edge(b)?], by: [by(x)?, by(y)?] })
    }
}

/// Places for panels nobody moved: one row in the middle, more rows where it is too long.
pub struct Slots {
    pub at: Vec<[f32; 2]>,
    /// The most a panel may be high, when there is another row under it.
    pub high: Option<f32>,
}

pub fn slots(panels: usize, screen: [f32; 2]) -> Slots {
    let columns = (((screen[0] - GAP) / (W + GAP)).floor().max(1.0) as usize).min(panels.max(1));
    let rows = panels.div_ceil(columns).max(1);
    let x = ((screen[0] - (columns as f32 * (W + GAP) - GAP)) / 2.0).round().max(0.0);
    let high = ((screen[1] - TOP - FOOT - GAP * (rows - 1) as f32) / rows as f32).floor().max(HEADER + ROW * 3.0 + PAD);
    let at = (0..columns * rows)
        .map(|n| [x + (n % columns) as f32 * (W + GAP), TOP + (n / columns) as f32 * (high + GAP)])
        .collect();
    Slots { at, high: (rows > 1).then_some(high) }
}

/// Whether two parts share more than a hairline.
pub fn overlap(a: Rect, b: Rect) -> bool {
    const HAIR: f32 = 0.5;
    a[0] + HAIR < b[0] + b[2] && b[0] + HAIR < a[0] + a[2] && a[1] + HAIR < b[1] + b[3] && b[1] + HAIR < a[1] + a[3]
}
