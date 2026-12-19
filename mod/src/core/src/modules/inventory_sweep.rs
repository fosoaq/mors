//! Inventory Sweep: hold Shift and drag across inventory/container slots to quick-move every
//! touched stack, interpolating cursor points so fast mouse movement never skips a slot.

use crate::module::{Category, Info};
use crate::setting::Setting;

pub const ID: &str = "inventory_sweep";

pub fn info() -> Info {
    Info::new(
        ID,
        "Inventory Sweep",
        Category::Player,
        "Hold Shift and drag the mouse over slots to quick-move every touched stack.",
    )
    .alias("sweep")
    .alias("drag_move")
    .safe()
    .setting(Setting::bool("shift_drag", "Shift + left drag", true))
    .setting(
        Setting::int("step_px", "Sample step", 4, 2, 16)
            .unit(" px")
            .help("Interpolate cursor path every N pixels so fast sweeps hit every slot."),
    )
}

/// A cursor sweep across the open inventory/container grid: one left press and the drag after it.
#[derive(Clone, Debug, Default)]
pub struct Sweep {
    last: Option<[f32; 2]>,
    visited: Vec<usize>,
}

impl Sweep {
    /// The left button went down at `pos`. `slot` under it got the press itself, so the drag leaves it.
    pub fn press(&mut self, pos: [f32; 2], slot: Option<usize>) {
        self.last = Some(pos);
        self.visited.clear();
        self.visited.extend(slot);
    }

    /// A move that sweeps nothing: the path goes on from here.
    pub fn skip(&mut self, pos: [f32; 2]) {
        self.last = Some(pos);
    }

    /// Interpolates points from the previous cursor position to `pos` spaced at most `step_px`.
    pub fn path(&mut self, pos: [f32; 2], step_px: f32) -> Vec<[f32; 2]> {
        let step_px = step_px.max(1.0);
        let Some(prev) = self.last.replace(pos) else {
            return vec![pos];
        };
        let dx = pos[0] - prev[0];
        let dy = pos[1] - prev[1];
        let dist = dx.hypot(dy);
        let n = (dist / step_px).ceil().max(1.0) as usize;
        let mut out = Vec::with_capacity(n);
        for i in 1..=n {
            let t = i as f32 / n as f32;
            out.push([prev[0] + dx * t, prev[1] + dy * t]);
        }
        out
    }

    /// Returns true once per `slot` during the current drag sweep.
    pub fn enter(&mut self, slot: usize) -> bool {
        if self.visited.contains(&slot) {
            return false;
        }
        self.visited.push(slot);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sweep_interpolates_4px_and_visits_each_slot_once() {
        let mut s = Sweep::default();
        s.press([10.0, 10.0], Some(3));
        let p = s.path([50.0, 10.0], 4.0);
        assert_eq!(p.len(), 10);
        assert_eq!(p.last(), Some(&[50.0, 10.0]));
        assert!(!s.enter(3));
        assert!(s.enter(5));
        assert!(!s.enter(5));
        s.press([50.0, 10.0], None);
        assert!(s.enter(5));
    }

    #[test]
    fn a_skipped_move_is_not_swept_later() {
        let mut s = Sweep::default();
        s.press([0.0, 0.0], None);
        s.skip([100.0, 0.0]);
        assert_eq!(s.path([104.0, 0.0], 4.0), vec![[104.0, 0.0]]);
    }
}
