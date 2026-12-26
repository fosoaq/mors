//! Highway Builder: digs and paves a straight road the way you face, walking along it: width,
//! height, floor (fill gaps or replace all of it), railings and mining above them, liquids
//! plugged, tools spared before they break, off when the blocks run out. Not done: restocking
//! from shulkers and ender chests, double mining, crystal traps.
//!
//! The road is counted in slices across it: slice 0 where you stood, growing the way you faced.
//! Lane 0 is the one you walk; the others lie to both sides of it.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "highway_builder";

pub fn info() -> Info {
    Info::new(ID, "Highway Builder", Category::World, "Digs and paves a road the way you face, and walks it.")
        .setting(Setting::int("width", "Width", 3, 1, 5))
        .setting(Setting::int("height", "Height", 3, 2, 5))
        .setting(
            Setting::choice("floor", "Floor", &["fill", "replace"], "fill")
                .help("Replace: every floor block one of the list."),
        )
        .setting(
            Setting::list(
                "blocks",
                "Blocks",
                &["obsidian", "crying_obsidian", "cobblestone", "cobbled_deepslate", "netherrack", "stone", "dirt"],
            )
            .of(crate::setting::Ids::Blocks),
        )
        .setting(Setting::bool("railings", "Railings", true))
        .setting(Setting::bool("above_rails", "Mine above railings", true).shown_when("railings", &["true"]))
        .setting(Setting::bool("liquids", "Plug liquids", true))
        .setting(Setting::int("per_tick", "Blocks placed a tick", 1, 1, 4))
        .setting(
            Setting::int("spare", "Spare tools", 10, 0, 100)
                .unit(" uses")
                .help("A tool with fewer uses left isn't used."),
        )
}

pub type Cell = [i32; 3];

/// What is in a cell, as the road cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// Air and what a block can be put into (grass, snow).
    Empty,
    Liquid,
    /// A block; whether it is one the road is made of.
    Block {
        listed: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    Dig(Cell),
    Place(Cell),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Road {
    /// Lane 0 of slice 0, at the walker's feet.
    pub origin: Cell,
    /// The way it goes: one of the four, as `[x, z]`.
    pub ahead: [i32; 2],
    pub width: i32,
    pub height: i32,
    pub replace: bool,
    pub railings: bool,
    pub above_rails: bool,
    pub liquids: bool,
}

impl Road {
    pub fn at(&self, slice: i32, lane: i32, up: i32) -> Cell {
        // Across the way: lanes grow to the left of it.
        let across = [self.ahead[1], -self.ahead[0]];
        [
            self.origin[0] + self.ahead[0] * slice + across[0] * lane,
            self.origin[1] + up,
            self.origin[2] + self.ahead[1] * slice + across[1] * lane,
        ]
    }

    /// The slice, lane and height of a cell.
    pub fn place_of(&self, c: Cell) -> [i32; 3] {
        let d = [c[0] - self.origin[0], c[2] - self.origin[2]];
        let slice = d[0] * self.ahead[0] + d[1] * self.ahead[1];
        let lane = d[0] * self.ahead[1] - d[1] * self.ahead[0];
        [slice, lane, c[1] - self.origin[1]]
    }

    /// The road's lanes, the walked one first, then outward: each has a neighbour laid before it.
    pub fn lanes(&self) -> Vec<i32> {
        let (low, high) = (-(self.width - 1) / 2, self.width / 2);
        let mut lanes: Vec<i32> = (low..=high).collect();
        lanes.sort_by_key(|l| (l.abs(), -l));
        lanes
    }

    /// What slice `slice` still needs, in the order to do it: liquids plugged, blocks dug from
    /// the top down (what falls comes down while its place is still worked), floor, railings.
    pub fn tasks(&self, slice: i32, found: &mut impl FnMut(Cell) -> Found) -> Vec<Task> {
        let lanes = self.lanes();
        let (low, high) = (lanes.iter().copied().min().unwrap_or(0), lanes.iter().copied().max().unwrap_or(0));
        let mut out = Vec::new();
        if self.liquids {
            // The road and what bounds it: the floor, the sides, the roof.
            for up in -1..=self.height {
                for lane in low - 1..=high + 1 {
                    let corner = (up == -1 || up == self.height) && (lane < low || lane > high);
                    let c = self.at(slice, lane, up);
                    if !corner && found(c) == Found::Liquid {
                        out.push(Task::Place(c));
                    }
                }
            }
        }
        let rails = if self.railings { vec![high + 1, low - 1] } else { Vec::new() };
        for up in (0..self.height).rev() {
            let beside = rails.iter().filter(|_| self.above_rails && up >= 1);
            for &lane in lanes.iter().chain(beside) {
                let c = self.at(slice, lane, up);
                if matches!(found(c), Found::Block { .. }) {
                    out.push(Task::Dig(c));
                }
            }
        }
        for &lane in &lanes {
            let c = self.at(slice, lane, -1);
            match found(c) {
                Found::Empty => out.push(Task::Place(c)),
                Found::Block { listed: false } if self.replace => out.push(Task::Dig(c)),
                _ => {}
            }
        }
        for &lane in &rails {
            // A rail stands on a block of its own, so it is never placed against nothing.
            let (under, rail) = (self.at(slice, lane, -1), self.at(slice, lane, 0));
            match found(rail) {
                Found::Empty => {
                    if found(under) == Found::Empty {
                        out.push(Task::Place(under));
                    }
                    out.push(Task::Place(rail));
                }
                Found::Block { listed: false } if self.replace => out.push(Task::Dig(rail)),
                _ => {}
            }
        }
        out.dedup();
        out
    }
}

#[derive(Clone, Debug, Default)]
pub struct State {
    /// The road being built, fixed when it starts.
    pub road: Option<Road>,
    /// The block being dug and how far (1 is broken).
    pub digging: Option<(Cell, f32)>,
    /// The forward key is held this tick.
    pub walk: bool,
    /// Ticks nothing could be done.
    pub stuck: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn road() -> Road {
        Road {
            origin: [0, 64, 0],
            ahead: [0, 1],
            width: 3,
            height: 3,
            replace: false,
            railings: true,
            above_rails: true,
            liquids: true,
        }
    }

    #[test]
    fn places_and_back() {
        for ahead in [[0, 1], [0, -1], [1, 0], [-1, 0]] {
            let r = Road { ahead, ..road() };
            let c = r.at(5, -2, 1);
            assert_eq!(r.place_of(c), [5, -2, 1]);
        }
        assert_eq!(Road { width: 4, ..road() }.lanes(), vec![0, 1, -1, 2]);
        assert_eq!(Road { width: 1, ..road() }.lanes(), vec![0]);
    }

    #[test]
    fn a_slice_is_dug_paved_and_railed() {
        let r = road();
        // Solid stone from the floor up.
        let mut world = |_: Cell| Found::Block { listed: false };
        let tasks = r.tasks(1, &mut world);
        // 3 × 3 of road and 2 above each rail; the floor and rails stay as they are.
        assert_eq!(tasks.len(), 13);
        assert!(tasks.iter().all(|t| matches!(t, Task::Dig(c) if c[1] >= 64)));
        assert!(matches!(tasks[0], Task::Dig(c) if c[1] == 66));
        // In the open: the floor from the walked lane out, then each rail on its block.
        let mut air = |_: Cell| Found::Empty;
        let tasks = r.tasks(1, &mut air);
        assert_eq!(tasks.len(), 7);
        assert_eq!(tasks[0], Task::Place(r.at(1, 0, -1)));
        assert_eq!(tasks[3], Task::Place(r.at(1, 2, -1)));
        assert_eq!(tasks[4], Task::Place(r.at(1, 2, 0)));
        // Done: nothing left.
        let mut built: HashMap<Cell, Found> = HashMap::new();
        for t in tasks {
            if let Task::Place(c) = t {
                built.insert(c, Found::Block { listed: true });
            }
        }
        assert_eq!(r.tasks(1, &mut |c| *built.get(&c).unwrap_or(&Found::Empty)), vec![]);
    }

    #[test]
    fn liquids_first_and_floor_replaced() {
        let r = Road { railings: false, replace: true, ..road() };
        let lava = r.at(2, 2, 1);
        let mut world = |c: Cell| {
            if c == lava {
                Found::Liquid
            } else if c[1] < 64 {
                Found::Block { listed: false }
            } else {
                Found::Empty
            }
        };
        let tasks = r.tasks(2, &mut world);
        assert_eq!(tasks[0], Task::Place(lava));
        assert_eq!(tasks[1..].iter().filter(|t| matches!(t, Task::Dig(c) if c[1] == 63)).count(), 3);
    }
}
