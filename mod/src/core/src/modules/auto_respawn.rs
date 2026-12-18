//! Auto Respawn: back from the death screen after a short wait.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_respawn";

pub fn info() -> Info {
    Info::new(ID, "Auto Respawn", Category::Player, "Respawns as soon as you die.")
        .setting(Setting::int("delay", "Delay", 10, 0, 100).unit(" ticks"))
        .setting(Setting::bool("coords", "Death coordinates", true).help("Says where you died."))
}

/// Ticks on the death screen.
#[derive(Clone, Debug, Default)]
pub struct Timer {
    dead: Option<u32>,
}

impl Timer {
    /// One tick; true when the respawn should be asked now (once per death).
    pub fn step(&mut self, on: bool, dead: bool, delay: u32) -> bool {
        if !dead {
            self.dead = None;
            return false;
        }
        let ticks = self.dead.get_or_insert(0);
        *ticks += 1;
        // The game ignores the button in the first second, as vanilla does.
        on && *ticks == delay.max(20) + 1
    }

    /// Whether this tick is the first on the death screen.
    pub fn just_died(&self) -> bool {
        self.dead == Some(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn once_after_the_delay_and_again_next_death() {
        let mut t = Timer::default();
        let fired: Vec<u32> = (1..=60).filter(|_| t.step(true, true, 30)).collect();
        assert_eq!(fired.len(), 1);
        assert!(!t.step(true, false, 30));
        let mut ticks = 0;
        while !t.step(true, true, 0) {
            ticks += 1;
        }
        assert_eq!(ticks, 20, "never before the game takes the click");
    }
}
