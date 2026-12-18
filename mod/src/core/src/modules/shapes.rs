//! What the player's own moves collide with, as Phase, Avoid Hazards, Block Walk and Collisions
//! change it (the fork's `self_block_shape` hook asks here for every block the move meets). The
//! game side fills `State` once a tick; the motion hook only reads it.

use std::collections::HashMap;

/// A block's collision shape as a module gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A full block.
    Full,
    /// The bottom quarter of the cell (Avoid Hazards' cap on plates and magma: walkable, not
    /// enterable).
    Cap,
    /// No collision at all.
    Empty,
}

impl Shape {
    pub fn code(self) -> u8 {
        match self {
            Shape::Full => 1,
            Shape::Cap => 2,
            Shape::Empty => 3,
        }
    }

    pub fn from_code(code: u8) -> Option<Shape> {
        match code {
            1 => Some(Shape::Full),
            2 => Some(Shape::Cap),
            3 => Some(Shape::Empty),
            _ => None,
        }
    }
}

/// Phase's rule while it walks through walls.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Walls {
    /// Sneaking on the ground lets the floor go too.
    pub sink: bool,
}

/// Filled by the game side each tick, read by the motion hook.
#[derive(Default)]
pub struct State {
    /// The local player's entity id; no other mover is changed.
    pub me: Option<i32>,
    /// By block state id: a shape code (`Shape::code`), 0 keeps the game's.
    pub states: Vec<u8>,
    /// Cells with a shape of their own (above magma), checked before `states`.
    pub cells: HashMap<[i32; 3], u8>,
    pub walls: Option<Walls>,
    /// The settings `states` was built from.
    pub built: Option<String>,
}

impl State {
    /// Whether the player `entity` moves through changed shapes now.
    pub fn active_for(&self, entity: i32) -> bool {
        self.me == Some(entity)
            && (self.walls.is_some() || !self.cells.is_empty() || self.states.iter().any(|&s| s != 0))
    }

    /// The shape of block `state` at `cell` for the player at height `feet`; None keeps the
    /// game's.
    pub fn shape(
        &self,
        entity: i32,
        state: u32,
        cell: [i32; 3],
        feet: f64,
        on_ground: bool,
        sneaking: bool,
    ) -> Option<Shape> {
        if self.me != Some(entity) {
            return None;
        }
        if let Some(w) = self.walls
            && (f64::from(cell[1]) >= feet - 1e-7 || (w.sink && sneaking && on_ground))
        {
            return Some(Shape::Empty);
        }
        if let Some(&code) = self.cells.get(&cell) {
            return Shape::from_code(code);
        }
        Shape::from_code(self.states.get(state as usize).copied().unwrap_or(0))
    }
}

/// Whether block `name` (a full id) is in a list of ids (`minecraft:` optional).
pub fn listed(list: &[String], name: &str) -> bool {
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    list.iter().map(|l| l.trim()).any(|l| !l.is_empty() && l.strip_prefix("minecraft:").unwrap_or(l) == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> State {
        State { me: Some(7), states: vec![0, 1, 2], ..State::default() }
    }

    #[test]
    fn only_the_local_player_is_changed() {
        let s = state();
        assert_eq!(s.shape(7, 1, [0, 64, 0], 64.0, true, false), Some(Shape::Full));
        assert_eq!(s.shape(8, 1, [0, 64, 0], 64.0, true, false), None);
        assert!(s.active_for(7) && !s.active_for(8));
    }

    #[test]
    fn walls_keep_the_floor_unless_sinking() {
        let mut s = state();
        s.walls = Some(Walls { sink: true });
        assert_eq!(s.shape(7, 0, [0, 64, 0], 64.0, true, false), Some(Shape::Empty));
        assert_eq!(s.shape(7, 1, [0, 63, 0], 64.0, true, false), Some(Shape::Full));
        assert_eq!(s.shape(7, 0, [0, 63, 0], 64.0, true, false), None);
        assert_eq!(s.shape(7, 1, [0, 63, 0], 64.0, true, true), Some(Shape::Empty));
    }

    #[test]
    fn cells_come_before_states() {
        let mut s = state();
        s.cells.insert([1, 65, 1], Shape::Cap.code());
        assert_eq!(s.shape(7, 0, [1, 65, 1], 64.0, true, false), Some(Shape::Cap));
        assert!(s.active_for(7));
    }

    #[test]
    fn nothing_changed_is_inactive() {
        let s = State { me: Some(7), states: vec![0, 0], ..State::default() };
        assert!(!s.active_for(7));
    }

    #[test]
    fn lists_match_with_or_without_namespace() {
        let l = vec!["cobweb".to_string(), "minecraft:snow".to_string()];
        assert!(listed(&l, "minecraft:cobweb") && listed(&l, "minecraft:snow"));
        assert!(!listed(&l, "minecraft:stone"));
    }
}
