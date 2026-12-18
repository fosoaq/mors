//! Silent Hotbar: while a module takes another slot (a tool, a weapon, a block), the hotbar
//! keeps showing your own, and the hand in view shows what is really held. The server is told
//! the real slot as ever.

use crate::module::{Category, Info};

pub const ID: &str = "silent_hotbar";

pub fn info() -> Info {
    Info::new(ID, "Silent Hotbar", Category::Render, "The hotbar keeps showing your slot while modules take others.")
        .safe()
}

/// Watches the selected slot around each tick of the modules: what changes within it is a
/// module's, what changed since is yours (or the server's).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    /// Your own slot, while a module holds another.
    shown: Option<usize>,
    /// The slot before the modules ran, and after they last did.
    before: usize,
    after: Option<usize>,
}

impl State {
    pub fn modules_begin(&mut self, selected: usize) {
        if self.after.is_some_and(|a| a != selected) {
            self.shown = None;
        }
        self.before = selected;
    }

    pub fn modules_end(&mut self, selected: usize) {
        if selected != self.before && self.shown.is_none() {
            self.shown = Some(self.before);
        }
        if self.shown == Some(selected) {
            self.shown = None;
        }
        self.after = Some(selected);
    }

    /// The slot to draw as selected instead of `selected`.
    pub fn shown(&self, selected: usize) -> Option<usize> {
        // Changed since the modules ran: yours, to be seen.
        self.shown.filter(|_| self.after == Some(selected))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_modules_switch_is_hidden_and_yours_is_not() {
        let mut s = State::default();
        let mut tick = |s: &mut State, start: usize, end: usize| {
            s.modules_begin(start);
            s.modules_end(end);
            s.shown(end)
        };
        assert_eq!(tick(&mut s, 0, 0), None);
        assert_eq!(tick(&mut s, 0, 3), Some(0));
        assert_eq!(tick(&mut s, 3, 5), Some(0));
        // Given back.
        assert_eq!(tick(&mut s, 5, 0), None);
        // Taken again, then you pick a slot yourself.
        assert_eq!(tick(&mut s, 0, 3), Some(0));
        assert_eq!(s.shown(7), None);
        assert_eq!(tick(&mut s, 7, 7), None);
        // A module's switch from your new one hides again.
        assert_eq!(tick(&mut s, 7, 2), Some(7));
    }
}
