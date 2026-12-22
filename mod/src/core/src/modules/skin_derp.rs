//! Skin Derp: your skin's layers (hat, jacket, sleeves, trousers, cape) flicker for everyone
//! (delay, random or every layer). Hand Derp, in the same packet, swaps your main hand back and
//! forth.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "skin_derp";
pub const HAND: &str = "hand_derp";

pub fn info() -> Info {
    Info::new(ID, "Skin Derp", Category::Player, "Makes your skin's layers flicker.")
        .setting(Setting::int("delay", "Delay", 2, 1, 40).unit(" ticks"))
        .setting(
            Setting::choice("mode", "Mode", &["random", "blink", "wave"], "random")
                .help("Random layers, all on and off, or one after another."),
        )
}

pub fn hand_info() -> Info {
    Info::new(HAND, "Hand Derp", Category::Player, "Swaps your main hand back and forth.")
        .setting(Setting::int("delay", "Delay", 4, 1, 40).unit(" ticks"))
}

/// The seven layer bits (PlayerModelPart: cape, jacket, sleeves, trouser legs, hat).
pub const ALL: u8 = 0x7F;

/// The layers shown at step `n`.
pub fn layers(mode: &str, n: u64) -> u8 {
    match mode {
        "blink" => {
            if n.is_multiple_of(2) {
                ALL
            } else {
                0
            }
        }
        "wave" => 1 << (n % 7),
        _ => {
            // splitmix64: a different mix of layers each step.
            let mut z = n.wrapping_add(0x9E37_79B9_7F4A_7C15);
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            ((z ^ (z >> 31)) as u8) & ALL
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes() {
        assert_eq!(layers("blink", 0), ALL);
        assert_eq!(layers("blink", 1), 0);
        assert_eq!(layers("wave", 3), 8);
        assert!((0..20).map(|n| layers("random", n)).all(|l| l <= ALL));
        assert_ne!(layers("random", 1), layers("random", 2));
    }
}
