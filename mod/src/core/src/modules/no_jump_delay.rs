//! No Jump Delay: no wait between jumps while jump is held.

use crate::module::{Category, Info};

pub const ID: &str = "no_jump_delay";

pub fn info() -> Info {
    Info::new(ID, "No Jump Delay", Category::Movement, "Jumps again the moment you land.")
}

/// The jump key as the game and the server get it: `wanted` now, `before` on the tick before, `airborne` off
/// the ground where holding jump does nothing. The game waits ten ticks between jumps only while jump stays
/// held, so a held key is let go in the air and pressed again on landing. A server that plays the input again
/// sees the same presses; cutting the wait on the client alone makes it set the player back after any jump
/// that lands early (onto a higher block, up from a slab). A press made in the air goes through (elytra).
pub fn jump(wanted: bool, before: bool, airborne: bool) -> bool {
    wanted && !(before && airborne)
}

#[cfg(test)]
mod tests {
    use super::jump;

    #[test]
    fn a_held_jump_is_let_go_in_the_air_and_pressed_on_landing() {
        // Press on the ground, two ticks up, landing: held all the way.
        let airborne = [false, true, true, false];
        let mut before = false;
        let told = airborne.map(|air| {
            let out = jump(true, before, air);
            before = true;
            out
        });
        assert_eq!(told, [true, false, false, true]);
        // A fresh press in the air is told as it is, and nothing is pressed for a key that is up.
        assert!(jump(true, false, true));
        assert!(!jump(false, true, false));
    }
}
