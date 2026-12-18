//! Silent Sneak: sends the crouch/sneak input flag to servers so sculk sensors and wardens ignore
//! your footsteps at normal speed, while optionally crouching locally (`visual_crouch` ON by default)
//! so the active state is always visible and won't surprise you against anticheat.

use crate::module::{Category, Info};
use crate::setting::Setting;

pub const ID: &str = "silent_sneak";
pub const SHIFT_FLAG: u8 = 0x20;

pub fn info() -> Info {
    Info::new(
        ID,
        "Silent Sneak",
        Category::Movement,
        "Sends server crouch packets so sculk sensors and wardens ignore footsteps while you move normally.",
    )
    .alias("silent")
    .alias("sculk_silent")
    .setting(
        Setting::bool("visual_crouch", "Visual crouch", true).help(
            "Show crouched player pose and lower 1st-person eye locally so you clearly see Silent Sneak is active.",
        ),
    )
    .setting(
        Setting::bool("drop_on_use", "Release on interact", true).help(
            "Temporarily drop added sneak when right-clicking blocks/mobs so chests and villagers open normally.",
        ),
    )
    .setting(
        Setting::int("use_cooldown", "Interact cooldown", 4, 1, 20)
            .shown_when("drop_on_use", &["on"])
            .help("Ticks to keep added sneak off after entity interaction."),
    )
    .setting(
        Setting::bool("hud_badge", "HUD badge", true).help("Show a compact indicator while Silent Sneak is active."),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    pub server: bool,
    pub alive: bool,
    pub riding: bool,
    pub spectator: bool,
}

pub fn wants_shift(enabled: bool, m: &Moment) -> bool {
    enabled && m.server && m.alive && !m.riding && !m.spectator
}

pub fn outgoing(input: u8, sending: bool) -> u8 {
    if sending { input | SHIFT_FLAG } else { input }
}

/// Clears the added sneak bit on a click when the player was NOT physically holding Shift
/// and either targeting an entity (`!is_block`) or holding an item against a block (`has_item`).
pub fn before_click(input: u8, real_shift: bool, is_block: bool, has_item: bool) -> Option<u8> {
    if real_shift || (input & SHIFT_FLAG) == 0 || (is_block && !has_item) {
        return None;
    }
    Some(input & !SHIFT_FLAG)
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub sending: bool,
    pub visual_active: bool,
    pub drop_ticks: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing() -> Moment {
        Moment { server: true, alive: true, riding: false, spectator: false }
    }

    #[test]
    fn sneak_flag_only_active_on_server_on_foot() {
        assert!(wants_shift(true, &playing()));
        assert!(!wants_shift(false, &playing()));
        assert!(!wants_shift(true, &Moment { server: false, ..playing() }));
        assert!(!wants_shift(true, &Moment { riding: true, ..playing() }));
        assert!(!wants_shift(true, &Moment { spectator: true, ..playing() }));
    }

    #[test]
    fn outgoing_and_before_click_behave_accurately() {
        assert_eq!(outgoing(0x01, true), 0x21);
        assert_eq!(outgoing(0x01, false), 0x01);
        assert_eq!(before_click(0x01 | SHIFT_FLAG, false, true, true), Some(0x01));
        assert_eq!(before_click(0x01 | SHIFT_FLAG, true, true, true), None);
        assert_eq!(before_click(SHIFT_FLAG, false, true, false), None);
        assert_eq!(before_click(SHIFT_FLAG, false, false, false), Some(0));
    }
}
