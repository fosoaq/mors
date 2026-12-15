//! Where the menu's parts are: places kept from the nearest edge, snapping while one is dragged,
//! and the row the panels stand in until they are moved.

use super::{FOOT, HEADER, PAD, ROW, TOP, W};
use crate::kit::Rect;

/// Between parts side by side, and between a part and the screen's edge.
pub const GAP: f32 = 10.0;
/// How near an edge has to be to pull.
const NEAR: f32 = 9.0;
/// How near another part must be, across, to be lined up with.
const ABREAST: f32 = 90.0;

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

/// `r` pulled to what is near: where it goes, and the lines it was pulled to (across, down).
/// `cut`: it ends where the screen does, so its lower edge is nothing to line up.
pub fn snap(r: Rect, cut: bool, others: &[Rect], screen: [f32; 2]) -> ([f32; 2], [Option<f32>; 2]) {
    let mut at = [r[0], r[1]];
    let mut guides = [None; 2];
    for a in 0..2 {
        let mut best: Option<(f32, f32)> = None;
        // `line` met by the part's start (0), middle (0.5) or end (1).
        let mut meet = |line: f32, part: f32| {
            if cut && a == 1 && part > 0.0 {
                return;
            }
            let d = line - (r[a] + r[a + 2] * part);
            if d.abs() < NEAR && best.is_none_or(|b| d.abs() < b.0.abs()) {
                best = Some((d, line));
            }
        };
        meet(GAP, 0.0);
        meet(screen[a] - GAP, 1.0);
        meet(screen[a] / 2.0, 0.5);
        for o in others.iter().filter(|o| o[1 - a] < r[1 - a] + r[3 - a] + ABREAST && o[1 - a] + o[3 - a] > r[1 - a] - ABREAST) {
            let (from, to) = (o[a], o[a] + o[a + 2]);
            meet(from, 0.0);
            meet(to, 1.0);
            meet(to + GAP, 0.0);
            meet(from - GAP, 1.0);
        }
        if let Some((d, line)) = best {
            at[a] += d;
            guides[a] = Some(line);
        }
    }
    (at, guides)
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
    let at = (0..columns * rows).map(|n| [x + (n % columns) as f32 * (W + GAP), TOP + (n / columns) as f32 * (high + GAP)]).collect();
    Slots { at, high: (rows > 1).then_some(high) }
}

pub fn overlap(a: Rect, b: Rect) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}
