//! The game-free parts of a Stealth Tunnel run: which keys walk a direction, where on the
//! dug segment the player is, what still fits in the inventory, and how cells are boxed for
//! drawing.

use std::collections::{HashMap, HashSet};

/// Movement keys held this tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Keys {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub sneak: bool,
    pub sprint: bool,
}

/// The WASD keys that walk toward (`dx`, `dz`) while looking along `yaw`: eight directions,
/// so the camera may look one way and the feet go another.
pub fn keys_toward(yaw: f32, dx: f64, dz: f64) -> Keys {
    let mut keys = Keys::default();
    if dx * dx + dz * dz < 1e-8 {
        return keys;
    }
    let want = (-dx).atan2(dz).to_degrees() as f32;
    // Positive: the wanted way is clockwise from the look, which is to the right.
    let turn = super::wrap_deg(want - yaw);
    keys.forward = turn.abs() <= 67.5;
    keys.backward = turn.abs() >= 112.5;
    keys.right = (22.5..=157.5).contains(&turn);
    keys.left = (-157.5..=-22.5).contains(&turn);
    keys
}

pub fn center(cell: [i32; 3]) -> [f64; 3] {
    [f64::from(cell[0]) + 0.5, f64::from(cell[1]), f64::from(cell[2]) + 0.5]
}

fn off_sq(pos: [f64; 3], cell: [i32; 3]) -> f64 {
    let c = center(cell);
    let (dx, dy, dz) = (pos[0] - c[0], pos[1] - c[1], pos[2] - c[2]);
    dx * dx + dy * dy * 0.25 + dz * dz
}

/// The index of the trail cell the player is in. Cells near `hint` are preferred, so a
/// corridor that passes itself does not make the index jump.
pub fn locate(trail: &[[i32; 3]], pos: [f64; 3], hint: usize) -> usize {
    let last = trail.len().saturating_sub(1);
    let best = |from: usize, to: usize| {
        (from..=to).filter_map(|i| trail.get(i).map(|&c| (i, off_sq(pos, c)))).min_by(|a, b| a.1.total_cmp(&b.1))
    };
    let near = best(hint.saturating_sub(3).min(last), (hint + 3).min(last));
    match near {
        Some((i, d)) if d <= 1.5 * 1.5 => i,
        _ => best(0, last).map_or(0, |(i, _)| i),
    }
}

/// How far the player is from the nearest trail cell, in blocks.
pub fn off_trail(trail: &[[i32; 3]], pos: [f64; 3]) -> f64 {
    trail.iter().map(|&c| off_sq(pos, c)).fold(f64::INFINITY, f64::min).sqrt()
}

/// The farthest index from `at` toward `goal` that lies on one straight, level run, at most
/// `ahead` cells away.
pub fn straight(trail: &[[i32; 3]], at: usize, goal: usize, ahead: usize) -> usize {
    let last = trail.len().saturating_sub(1);
    let (at, goal) = (at.min(last), goal.min(last));
    if at == goal {
        return at;
    }
    let step = |i: usize| if goal > i { i + 1 } else { i - 1 };
    let first = step(at);
    let delta = |a: usize, b: usize| [trail[b][0] - trail[a][0], trail[b][1] - trail[a][1], trail[b][2] - trail[a][2]];
    let way = delta(at, first);
    let mut end = first;
    for _ in 1..ahead {
        if end == goal || way[1] != 0 {
            break;
        }
        let next = step(end);
        if delta(end, next) != way {
            break;
        }
        end = next;
    }
    end
}

/// The point to walk to on the way from trail index `at` to `goal`: the end of the straight
/// run, or first the middle of this cell when the player is too far to one side to fit a
/// one-wide turn.
pub fn waypoint(trail: &[[i32; 3]], at: usize, goal: usize, pos: [f64; 3]) -> [f64; 3] {
    let last = trail.len().saturating_sub(1);
    let (at, goal) = (at.min(last), goal.min(last));
    if at == goal {
        return center(trail[at]);
    }
    let next = if goal > at { at + 1 } else { at - 1 };
    let here = center(trail[at]);
    let side = if trail[next][0] != trail[at][0] { (pos[2] - here[2]).abs() } else { (pos[0] - here[0]).abs() };
    if side > 0.2 { here } else { center(trail[straight(trail, at, goal, 3)]) }
}

/// Whether the run back is over at trail index `at`: the farthest open block, at index `first`,
/// is `in_reach` again, and no drop is left farther back. `drop` is the lowest index with an item
/// lying in an open cell: sealed over, it would be lost in the rock.
pub fn run_back_done(at: usize, first: usize, in_reach: bool, drop: Option<usize>) -> bool {
    let close = first < at && at - first <= 3 && in_reach;
    at == 0
        || match drop {
            None => close,
            Some(drop) => at <= drop && (close || at <= first),
        }
}

/// What still fits in the 36 inventory slots.
#[derive(Clone, Debug, Default)]
pub struct Room {
    empty: usize,
    partial: HashMap<String, u32>,
}

impl Room {
    /// `stacks` are the carried ones as (item, count); `empty` the free slots, of which
    /// `keep` must stay free.
    pub fn new<'a>(stacks: impl Iterator<Item = (&'a str, u32)>, empty: usize, keep: usize) -> Self {
        let mut partial: HashMap<String, u32> = HashMap::new();
        for (item, count) in stacks {
            if count < 64 {
                *partial.entry(item.to_owned()).or_default() += 64 - count;
            }
        }
        Self { empty: empty.saturating_sub(keep), partial }
    }

    /// Puts one of `item` in; false if there is no room left for it.
    pub fn take(&mut self, item: &str) -> bool {
        if let Some(left) = self.partial.get_mut(item)
            && *left > 0
        {
            *left -= 1;
            return true;
        }
        if self.empty == 0 {
            return false;
        }
        self.empty -= 1;
        self.partial.insert(item.to_owned(), 63);
        true
    }
}

/// Cells as few boxes as a greedy pass makes of them, each (lowest cell, highest cell), so a
/// corridor is drawn as one shape and not block by block.
pub fn merge_cells(cells: &[[i32; 3]]) -> Vec<([i32; 3], [i32; 3])> {
    let mut left: HashSet<[i32; 3]> = cells.iter().copied().collect();
    let mut sorted: Vec<[i32; 3]> = left.iter().copied().collect();
    sorted.sort_unstable();
    let mut out = Vec::new();
    for from in sorted {
        if !left.contains(&from) {
            continue;
        }
        let mut to = from;
        for axis in [0usize, 2, 1] {
            loop {
                let mut face = (from, to);
                face.0[axis] = to[axis] + 1;
                face.1[axis] = to[axis] + 1;
                if all_in(&left, face) {
                    to[axis] += 1;
                } else {
                    break;
                }
            }
        }
        for x in from[0]..=to[0] {
            for y in from[1]..=to[1] {
                for z in from[2]..=to[2] {
                    left.remove(&[x, y, z]);
                }
            }
        }
        out.push((from, to));
    }
    out
}

fn all_in(cells: &HashSet<[i32; 3]>, (from, to): ([i32; 3], [i32; 3])) -> bool {
    (from[0]..=to[0]).all(|x| (from[1]..=to[1]).all(|y| (from[2]..=to[2]).all(|z| cells.contains(&[x, y, z]))))
}

/// The turns of a path only: the points where its direction changes, so it draws as long
/// lines.
pub fn corners(path: &[[i32; 3]]) -> Vec<[i32; 3]> {
    let mut out: Vec<[i32; 3]> = Vec::with_capacity(path.len());
    for (i, &p) in path.iter().enumerate() {
        let turns = match (i.checked_sub(1).and_then(|j| path.get(j)), path.get(i + 1)) {
            (Some(a), Some(b)) => (0..3).any(|k| p[k] - a[k] != b[k] - p[k]),
            _ => true,
        };
        if turns {
            out.push(p);
        }
    }
    out
}

/// Whether `p` is within `range` cells (a cube) of any cell of `path`.
pub fn near(path: &[[i32; 3]], p: [i32; 3], range: i32) -> bool {
    path.iter().any(|c| (0..3).all(|k| (c[k] - p[k]).abs() <= range))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(k: Keys) -> [bool; 4] {
        [k.forward, k.backward, k.left, k.right]
    }

    #[test]
    fn keys_follow_the_way_whatever_the_look() {
        // Yaw 0 looks toward +Z; east (+X) is to the left.
        assert_eq!(held(keys_toward(0.0, 0.0, 1.0)), [true, false, false, false]);
        assert_eq!(held(keys_toward(0.0, 0.0, -1.0)), [false, true, false, false]);
        assert_eq!(held(keys_toward(0.0, 1.0, 0.0)), [false, false, true, false]);
        assert_eq!(held(keys_toward(0.0, -1.0, 0.0)), [false, false, false, true]);
        // Looking back at what is sealed while going on: the back key.
        assert_eq!(held(keys_toward(180.0, 0.0, 1.0)), [false, true, false, false]);
        assert_eq!(held(keys_toward(-90.0, 1.0, 1.0)), [true, false, false, true]);
        assert_eq!(held(keys_toward(0.0, 0.0, 0.0)), [false; 4]);
    }

    #[test]
    fn the_player_is_found_on_the_trail_near_the_hint() {
        // A U-turn: index 0 and index 4 are side by side.
        let trail = [[0, 70, 0], [1, 70, 0], [2, 70, 0], [2, 70, 1], [1, 70, 1], [0, 70, 1]];
        assert_eq!(locate(&trail, [1.5, 70.0, 0.5], 0), 1);
        assert_eq!(locate(&trail, [0.6, 70.0, 1.5], 5), 5);
        assert_eq!(locate(&trail, [2.4, 70.0, 1.6], 3), 3);
        assert!(off_trail(&trail, [9.5, 70.0, 0.5]) > 6.0);
        assert_eq!(locate(&[], [0.0; 3], 3), 0);
    }

    #[test]
    fn walking_goes_to_the_end_of_a_straight_run_and_lines_up_at_turns() {
        let trail = [[0, 70, 0], [1, 70, 0], [2, 70, 0], [3, 70, 0], [4, 70, 0], [4, 70, 1], [4, 70, 2]];
        assert_eq!(straight(&trail, 0, 6, 3), 3);
        assert_eq!(straight(&trail, 3, 6, 3), 4);
        assert_eq!(straight(&trail, 4, 6, 3), 6);
        assert_eq!(straight(&trail, 6, 0, 3), 4);
        assert_eq!(straight(&trail, 2, 2, 3), 2);
        // At the corner but 0.3 short of its middle: the middle first.
        assert_eq!(waypoint(&trail, 4, 6, [4.2, 70.0, 0.5]), [4.5, 70.0, 0.5]);
        assert_eq!(waypoint(&trail, 4, 6, [4.45, 70.0, 0.5]), [4.5, 70.0, 2.5]);
        // A step up ends the run.
        let up = [[0, 70, 0], [1, 71, 0], [2, 71, 0]];
        assert_eq!(straight(&up, 0, 2, 3), 1);
    }

    #[test]
    fn the_run_back_goes_as_far_as_the_drops() {
        // Three blocks short of the farthest open one is near enough to seal it from.
        assert!(run_back_done(4, 1, true, None));
        assert!(!run_back_done(5, 1, true, None));
        // A drop left in that stretch is walked to first, and one nearer the end changes nothing.
        assert!(!run_back_done(4, 1, true, Some(2)));
        assert!(run_back_done(2, 1, true, Some(2)));
        assert!(!run_back_done(9, 1, true, Some(12)));
        assert!(run_back_done(4, 1, true, Some(12)));
        assert!(!run_back_done(2, 1, true, Some(1)));
        assert!(run_back_done(1, 1, true, Some(1)));
        assert!(run_back_done(0, 1, false, Some(0)));
    }

    #[test]
    fn room_fills_partial_stacks_before_empty_slots() {
        let carried = [("minecraft:netherrack", 63u32), ("minecraft:basalt", 64)];
        let mut room = Room::new(carried.into_iter(), 2, 1);
        assert!(room.take("minecraft:netherrack"), "the last of the stack");
        assert!(room.take("minecraft:basalt"), "opens the one free slot");
        assert!(!room.take("minecraft:netherrack"), "the other slot is kept");
        for _ in 0..63 {
            assert!(room.take("minecraft:basalt"));
        }
        assert!(!room.take("minecraft:basalt"));
    }

    #[test]
    fn a_corridor_is_one_box() {
        let mut cells = Vec::new();
        for x in 0..8 {
            cells.push([x, 70, 0]);
            cells.push([x, 71, 0]);
        }
        assert_eq!(merge_cells(&cells), vec![([0, 70, 0], [7, 71, 0])]);
        cells.push([7, 70, 1]);
        cells.push([7, 71, 1]);
        assert_eq!(merge_cells(&cells).len(), 2);
    }

    #[test]
    fn a_path_draws_as_its_turns() {
        let path = [[0, 70, 0], [1, 70, 0], [2, 70, 0], [2, 70, 1], [2, 70, 2]];
        assert_eq!(corners(&path), vec![[0, 70, 0], [2, 70, 0], [2, 70, 2]]);
        assert!(near(&path, [3, 71, 3], 1));
        assert!(!near(&path, [5, 70, 0], 1));
    }
}
