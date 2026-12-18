//! Item Scroller: hold Shift and the left button and sweep the cursor over slots: each slot you
//! pass is shift-clicked over to the other side, as if you shift-clicked them one by one (the
//! delay).

use crate::{
    module::{Category, Info},
    setting::Setting,
};
use std::collections::VecDeque;

pub const ID: &str = "item_scroller";

pub fn info() -> Info {
    Info::new(ID, "Item Scroller", Category::Player, "Shift and drag over slots to move every stack you pass.")
        .setting(Setting::int("delay", "Delay", 1, 0, 20).unit(" ticks"))
}

/// A sweep in progress.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// The left button went down on a screen and hasn't come up.
    pub down: bool,
    /// Slots passed this sweep (the first is the game's own shift-click).
    visited: Vec<usize>,
    queue: VecDeque<usize>,
    pub wait: u32,
    /// Cursor points dragged through (and whether Shift was down), for the next frame to resolve
    /// into slots: a quick sweep can pass several slots within one frame.
    points: Vec<([f32; 2], bool)>,
}

impl State {
    pub fn press(&mut self) {
        *self = State { down: true, wait: self.wait, ..State::default() };
    }

    pub fn release(&mut self) {
        self.down = false;
    }

    /// The cursor was dragged to `at`.
    pub fn drag(&mut self, at: [f32; 2], shift: bool) {
        if self.down && shift && self.points.len() < 256 {
            self.points.push((at, shift));
        }
    }

    /// The points dragged through since the last frame.
    pub fn take_points(&mut self) -> Vec<([f32; 2], bool)> {
        std::mem::take(&mut self.points)
    }

    /// The cursor was over `slot` during a sweep with Shift held (or `shift` false: nothing).
    pub fn hover(&mut self, slot: usize, shift: bool) {
        if !shift || self.visited.contains(&slot) || self.visited.len() >= 128 {
            return;
        }
        // The slot pressed on was moved by the game's own shift-click.
        if !self.visited.is_empty() {
            self.queue.push_back(slot);
        }
        self.visited.push(slot);
    }

    /// The next slot to move this tick, `delay` ticks apart.
    pub fn next(&mut self, delay: u32) -> Option<usize> {
        if self.wait > 0 {
            self.wait -= 1;
            return None;
        }
        let s = self.queue.pop_front()?;
        self.wait = delay;
        Some(s)
    }

    /// The screen closed: nothing left to move.
    pub fn clear(&mut self) {
        *self = State::default();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_sweep_moves_each_slot_passed_once_but_the_first() {
        let mut s = super::State::default();
        s.drag([1.0, 1.0], true);
        assert!(s.take_points().is_empty(), "no button down");
        s.press();
        s.drag([1.0, 1.0], true);
        assert_eq!(s.take_points().len(), 1);
        for slot in [3, 3, 4, 5, 4] {
            s.hover(slot, true);
        }
        s.hover(6, false);
        assert_eq!(s.next(1), Some(4));
        assert_eq!(s.next(1), None);
        assert_eq!(s.next(1), Some(5));
        assert_eq!(s.next(1), None);
        assert_eq!(s.next(1), None);
    }
}
