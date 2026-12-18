//! TP Aura: the server is hopped next to an enemy by position packets, the blow struck, and the
//! player hopped back (or left there): range, after the attack return or stay, hold, step length.
//! The player's own view stays put while the server's player is away.
//!
//! A server checks every move: its length against the packets since its tick (vanilla allows
//! 100 m² a packet) and its collisions, resolved up/down first, then the two horizontal axes. So
//! a route is found through free cells and cut into straight hops no longer than `step`, one a
//! tick, each clear along that order.

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape},
    setting::Setting,
};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

pub const ID: &str = "tp_aura";

pub fn info() -> Info {
    Info::new(ID, "TP Aura", Category::Combat, "Hops the server to enemies out of reach, strikes and comes back.")
        .setting(Setting::float("range", "Range", 20.0, 6.0, 60.0, 1.0).unit(" m"))
        .setting(Setting::float("reach", "Strike reach", 2.8, 1.5, 6.0, 0.1).unit(" m"))
        .setting(Setting::choice("after", "After the blow", &["return", "stay"], "return"))
        .setting(Setting::int("hold", "Hold", 10, 1, 40).unit(" ticks").help("Longest wait there for the blow."))
        .setting(
            Setting::float("step", "Hop length", 7.0, 2.0, 9.5, 0.5)
                .unit(" m")
                .help("Over 7 a busy server may send you back."),
        )
        .setting(Setting::int("delay", "Delay", 10, 0, 100).unit(" ticks").help("Between trips."))
        .setting(Setting::bool("route", "Show the route", true))
        .setting(Setting::bool("players", "Players", true).group("Targets"))
        .setting(Setting::bool("mobs", "Hostile mobs", false).group("Targets"))
}

pub type Cell = [i32; 3];

/// A player's feet at the middle of a cell.
pub fn stand(c: Cell) -> [f64; 3] {
    [f64::from(c[0]) + 0.5, f64::from(c[1]), f64::from(c[2]) + 0.5]
}

pub fn cell_of(p: [f64; 3]) -> Cell {
    [p[0].floor() as i32, p[1].floor() as i32, p[2].floor() as i32]
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// Whether a player's box (0.6 × 1.8) with feet anywhere between `a` and `b` (a box of feet
/// positions) meets only free cells.
fn leg_free(free: &mut impl FnMut(Cell) -> bool, a: [f64; 3], b: [f64; 3]) -> bool {
    const EPS: f64 = 1e-4;
    let lo = |k: usize, pad: f64| (a[k].min(b[k]) - pad + EPS).floor() as i32;
    let hi = |k: usize, pad: f64| (a[k].max(b[k]) + pad - EPS).floor() as i32;
    let (x0, x1, y0, y1, z0, z1) =
        (lo(0, 0.3), hi(0, 0.3), lo(1, 0.0), (a[1].max(b[1]) + 1.8 - EPS).floor() as i32, lo(2, 0.3), hi(2, 0.3));
    (x0..=x1).all(|x| (y0..=y1).all(|y| (z0..=z1).all(|z| free([x, y, z]))))
}

/// A straight move from `a` to `b` as a server resolves it: the height first, then x and z. Both
/// orders of the last two are asked to be clear (the server takes the longer axis first).
pub fn clear_hop(free: &mut impl FnMut(Cell) -> bool, a: [f64; 3], b: [f64; 3]) -> bool {
    let up = [a[0], b[1], a[2]];
    let x_first = [b[0], b[1], a[2]];
    let z_first = [a[0], b[1], b[2]];
    leg_free(free, a, up)
        && leg_free(free, up, x_first)
        && leg_free(free, x_first, b)
        && leg_free(free, up, z_first)
        && leg_free(free, z_first, b)
}

#[derive(PartialEq)]
struct Open {
    score: f64,
    cell: Cell,
}

impl Eq for Open {}
impl Ord for Open {
    fn cmp(&self, other: &Self) -> Ordering {
        other.score.total_cmp(&self.score)
    }
}
impl PartialOrd for Open {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A* from the cell at `from` through cells a player fits in (feet and head free), steps to the
/// six neighbours, to the first one `goal` accepts; `toward` guides it. The cells walked, the
/// start's first. None past `limit` cells.
pub fn search(
    free: &mut impl FnMut(Cell) -> bool,
    from: Cell,
    toward: [f64; 3],
    mut goal: impl FnMut(Cell) -> bool,
    limit: usize,
) -> Option<Vec<Cell>> {
    let mut fits = |c: Cell| free(c) && free([c[0], c[1] + 1, c[2]]);
    let estimate = |c: Cell| distance(stand(c), toward);
    // Cell → (steps from the start, the cell before it).
    let mut seen: HashMap<Cell, (u32, Cell)> = HashMap::from([(from, (0, from))]);
    let mut open = BinaryHeap::from([Open { score: estimate(from), cell: from }]);
    let mut looked = 0;
    while let Some(Open { cell, .. }) = open.pop() {
        if goal(cell) {
            let mut path = vec![cell];
            let mut at = cell;
            while at != from {
                at = seen[&at].1;
                path.push(at);
            }
            path.reverse();
            return Some(path);
        }
        looked += 1;
        if looked > limit {
            return None;
        }
        let cost = seen[&cell].0 + 1;
        for d in [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
            let next = [cell[0] + d[0], cell[1] + d[1], cell[2] + d[2]];
            if seen.get(&next).is_some_and(|s| s.0 <= cost) || !fits(next) {
                continue;
            }
            seen.insert(next, (cost, cell));
            open.push(Open { score: f64::from(cost) + estimate(next), cell: next });
        }
    }
    None
}

/// The most a hop goes up or down: a hop down says it landed, and a server hurts for a fall of
/// over 3 blocks (the way back runs each hop the other way).
const FALL: f64 = 2.9;

/// The walked cells cut into hops: from `start` (the player's exact position) always to the
/// farthest cell within `step` that a straight move reaches. The first point is `start`. None if
/// even the next cell can't be hopped to (the player squeezed against a block).
pub fn hops(free: &mut impl FnMut(Cell) -> bool, start: [f64; 3], cells: &[Cell], step: f64) -> Option<Vec<[f64; 3]>> {
    let points: Vec<[f64; 3]> = cells.iter().map(|&c| stand(c)).collect();
    // The start cell's middle is only a stop if the first real hop needs it.
    let mut out = vec![start];
    let mut here = start;
    let mut next = 0;
    if points.len() > 1 && distance(start, points[0]) < 1e-6 {
        next = 1;
    }
    while next < points.len() {
        let far = (next..points.len()).rev().find(|&i| {
            distance(here, points[i]) <= step
                && (points[i][1] - here[1]).abs() <= FALL
                && clear_hop(free, here, points[i])
                && clear_hop(free, points[i], here)
        })?;
        here = points[far];
        out.push(here);
        next = far + 1;
    }
    Some(out)
}

/// Where a trip is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    /// Hopping to the target.
    Going,
    /// Beside it; ticks left to wait for the blow.
    Attack(u32),
    /// Hopping back.
    Returning,
    /// Ticks before the next trip.
    Rest(u32),
}

/// What a tick of the trip asks of the game.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Nothing,
    /// Tell the server the player is here.
    Hop([f64; 3]),
    /// Strike the target if the blow is charged and it is within reach; answer with `struck`.
    Strike,
    /// The server's player stays here: move the player's own there.
    Land([f64; 3]),
}

#[derive(Default)]
pub struct State {
    pub phase: Phase,
    /// The hops, the starting point first.
    pub path: Vec<[f64; 3]>,
    /// The point the server has the player at.
    pub at: usize,
    pub target: u32,
}

impl State {
    /// The server's player is somewhere else than the player's own: the game's moves are held.
    pub fn away(&self) -> bool {
        matches!(self.phase, Phase::Going | Phase::Attack(_) | Phase::Returning)
    }

    /// Where the server has the player, while away.
    pub fn there(&self) -> Option<[f64; 3]> {
        self.away().then(|| self.path.get(self.at).copied()).flatten()
    }

    pub fn start(&mut self, target: u32, path: Vec<[f64; 3]>, hold: u32) {
        self.target = target;
        self.at = 0;
        self.phase = if path.len() > 1 { Phase::Going } else { Phase::Attack(hold) };
        self.path = path;
    }

    /// One tick. `go_on`: the module is on and the target still there (a trip under way comes
    /// back when not).
    pub fn tick(&mut self, go_on: bool, hold: u32, stay: bool, delay: u32) -> Act {
        match self.phase {
            Phase::Idle => Act::Nothing,
            Phase::Rest(n) => {
                self.phase = if n == 0 { Phase::Idle } else { Phase::Rest(n - 1) };
                Act::Nothing
            }
            Phase::Going if !go_on => {
                self.phase = Phase::Returning;
                Act::Nothing
            }
            Phase::Going => {
                self.at += 1;
                if self.at + 1 >= self.path.len() {
                    self.phase = Phase::Attack(hold);
                }
                Act::Hop(self.path[self.at])
            }
            Phase::Attack(left) => {
                if go_on && left > 0 {
                    self.phase = Phase::Attack(left - 1);
                    Act::Strike
                } else {
                    self.leave(go_on && stay, delay)
                }
            }
            Phase::Returning => {
                if self.at == 0 {
                    self.phase = Phase::Rest(delay);
                    return Act::Nothing;
                }
                self.at -= 1;
                let to = self.path[self.at];
                if self.at == 0 {
                    self.phase = Phase::Rest(delay);
                }
                Act::Hop(to)
            }
        }
    }

    /// The blow went: leave (back, or stay there).
    pub fn struck(&mut self, stay: bool, delay: u32) -> Act {
        self.leave(stay, delay)
    }

    fn leave(&mut self, stay: bool, delay: u32) -> Act {
        if stay {
            self.phase = Phase::Rest(delay);
            return self.path.get(self.at).copied().map_or(Act::Nothing, Act::Land);
        }
        self.phase = Phase::Returning;
        Act::Nothing
    }

    /// The server moved the player itself, or the world changed: the trip is over.
    pub fn reset(&mut self, rest: u32) {
        *self = Self { phase: Phase::Rest(rest), ..Self::default() };
    }
}

/// The route of a trip under way, drawn through walls, and where the server has the player.
pub fn draw(r: &Registry, state: &State, scene: &mut Scene) {
    if !r.is_on(ID) || !r.bool(ID, "route") || !state.away() {
        return;
    }
    for pair in state.path.windows(2) {
        scene.add(Shape::Line { from: pair[0], to: pair[1], color: 0xFFFF_9A4D, width: 2.0 }, true);
    }
    if let Some(at) = state.there() {
        scene.add(Shape::Line { from: at, to: [at[0], at[1] + 1.8, at[2]], color: 0xFFFF_FFFF, width: 3.0 }, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A floor under y = 0 and a wall at x = 5 up to y = 2, with an end at z = 3.
    fn world(c: Cell) -> bool {
        c[1] >= 0 && !(c[0] == 5 && c[1] <= 2 && c[2] < 3 && c[2] > -3)
    }

    #[test]
    fn goes_round_a_wall_in_hops_it_can_make() {
        let start = [0.5, 0.0, 0.5];
        let cells = search(&mut world, cell_of(start), stand([10, 0, 0]), |c| c == [10, 0, 0], 5000).unwrap();
        assert!(cells.iter().all(|&c| world(c)));
        let path = hops(&mut world, start, &cells, 7.0).unwrap();
        assert_eq!(path[0], start);
        assert_eq!(*path.last().unwrap(), stand([10, 0, 0]));
        assert!(path.len() < cells.len());
        for pair in path.windows(2) {
            assert!(distance(pair[0], pair[1]) <= 7.0);
            assert!(clear_hop(&mut world, pair[0], pair[1]));
            assert!(clear_hop(&mut world, pair[1], pair[0]));
        }
    }

    #[test]
    fn a_wall_blocks_a_straight_hop() {
        assert!(!clear_hop(&mut world, [3.5, 0.0, 0.5], [7.5, 0.0, 0.5]));
        // Over it: the height goes first.
        assert!(clear_hop(&mut world, [3.5, 4.0, 0.5], [7.5, 4.0, 0.5]));
        assert!(search(&mut |c| c[1] == 0 && c[0] < 3, [0, 0, 0], stand([9, 0, 0]), |c| c == [9, 0, 0], 500).is_none());
    }

    #[test]
    fn a_trip_goes_strikes_and_returns() {
        let mut s = State::default();
        s.start(7, vec![[0.0; 3], [5.0, 0.0, 0.0], [9.0, 0.0, 0.0]], 5);
        assert_eq!(s.tick(true, 5, false, 3), Act::Hop([5.0, 0.0, 0.0]));
        assert_eq!(s.tick(true, 5, false, 3), Act::Hop([9.0, 0.0, 0.0]));
        assert_eq!(s.tick(true, 5, false, 3), Act::Strike);
        assert_eq!(s.struck(false, 3), Act::Nothing);
        assert_eq!(s.tick(true, 5, false, 3), Act::Hop([5.0, 0.0, 0.0]));
        assert!(s.away());
        assert_eq!(s.tick(true, 5, false, 3), Act::Hop([0.0; 3]));
        assert_eq!(s.phase, Phase::Rest(3));
        assert!(!s.away());
    }

    #[test]
    fn a_lost_target_brings_the_trip_back_and_stay_lands() {
        let mut s = State::default();
        s.start(7, vec![[0.0; 3], [5.0, 0.0, 0.0], [9.0, 0.0, 0.0]], 5);
        s.tick(true, 5, true, 3);
        assert_eq!(s.tick(false, 5, true, 3), Act::Nothing);
        assert_eq!(s.tick(false, 5, true, 3), Act::Hop([0.0; 3]));
        s.start(7, vec![[0.0; 3], [5.0, 0.0, 0.0]], 5);
        s.tick(true, 5, true, 3);
        assert_eq!(s.struck(true, 3), Act::Land([5.0, 0.0, 0.0]));
        assert!(!s.away());
    }
}
