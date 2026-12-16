//! Sprint: always sprints when the player walks (forward, or any way with Omni). It stops in water
//! unless asked.

use crate::{module::{Category, Info}, setting::Setting};

pub const ID: &str = "sprint";

pub fn info() -> Info {
    Info::new(ID, "Sprint", Category::Movement, "Sprints whenever you walk.")
        .setting(Setting::bool("omni", "Omni", false).help("Also sideways and backwards (servers may see it)."))
        .setting(Setting::bool("water", "In water", false).help("Also in water (swimming)."))
}

/// The movement keys this tick, as far as sprinting cares.
#[derive(Clone, Copy, Debug, Default)]
pub struct Keys {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub sneak: bool,
}

/// Whether the sprint key should count as held.
pub fn sprint(keys: Keys, omni: bool) -> bool {
    if keys.sneak {
        return false;
    }
    if omni {
        keys.forward || keys.backward || keys.left || keys.right
    } else {
        keys.forward && !keys.backward
    }
}

/// Tracks raw forward press/release events so fast double-taps (< 50 ms tap or gap, which fall
/// between 20 Hz ticks) still start sprinting reliably on all platforms.
#[derive(Clone, Copy, Debug, Default)]
pub struct DoubleTap {
    last_press_ms: Option<u64>,
    released: bool,
    triggered: bool,
}

impl DoubleTap {
    pub fn on_forward(&mut self, pressed: bool, now_ms: u64, window_ticks: i32) {
        if window_ticks <= 0 {
            self.cancel();
            return;
        }
        if pressed {
            let window_ms = (window_ticks as u64).saturating_mul(50);
            if self.released && self.last_press_ms.is_some_and(|prev| now_ms.saturating_sub(prev) <= window_ms) {
                self.triggered = true;
                self.last_press_ms = None;
                self.released = false;
            } else {
                self.last_press_ms = Some(now_ms);
                self.released = false;
            }
        } else if self.last_press_ms.is_some() {
            self.released = true;
        }
    }

    pub fn cancel(&mut self) {
        self.last_press_ms = None;
        self.released = false;
        self.triggered = false;
    }

    pub fn take_trigger(&mut self) -> bool {
        std::mem::take(&mut self.triggered)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forward_only_unless_omni() {
        let fwd = Keys { forward: true, ..Keys::default() };
        let side = Keys { left: true, ..Keys::default() };
        assert!(sprint(fwd, false));
        assert!(!sprint(side, false));
        assert!(sprint(side, true));
        assert!(!sprint(Keys { sneak: true, ..fwd }, true));
        assert!(!sprint(Keys { backward: true, ..fwd }, false), "forward and back cancel");
    }

    #[test]
    fn fast_double_tap_within_one_tick_triggers_sprint() {
        let mut dt = DoubleTap::default();
        // Press, release 20ms later, press again 20ms later — all inside a single 50ms tick.
        dt.on_forward(true, 1000, 7);
        dt.on_forward(false, 1020, 7);
        dt.on_forward(true, 1040, 7);
        assert!(dt.take_trigger());
        assert!(!dt.take_trigger(), "consumed once");

        // Outside the configured sprint window (7 * 50 = 350ms) does not trigger.
        dt.on_forward(true, 2000, 7);
        dt.on_forward(false, 2050, 7);
        dt.on_forward(true, 2400, 7);
        assert!(!dt.take_trigger());

        // Disabled window (0) never triggers.
        dt.on_forward(true, 3000, 0);
        dt.on_forward(false, 3020, 0);
        dt.on_forward(true, 3040, 0);
        assert!(!dt.take_trigger());

        // Cancelled by back/sneak between taps.
        dt.on_forward(true, 4000, 7);
        dt.on_forward(false, 4030, 7);
        dt.cancel();
        dt.on_forward(true, 4060, 7);
        assert!(!dt.take_trigger());
    }
}
