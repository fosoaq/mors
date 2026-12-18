//! Mob Owners: the owner's name over tamed animals. Names come from the player list; an owner not
//! listed shows as part of its id.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "mob_owners";

pub fn info() -> Info {
    Info::new(ID, "Mob Owners", Category::Render, "Shows who owns a tamed animal.")
        .safe()
        .setting(Setting::float("range", "Range", 32.0, 4.0, 128.0, 4.0).unit("blocks"))
}

/// The UUID the game keeps as four ints, most significant first.
pub fn uuid(parts: [i32; 4]) -> u128 {
    parts.iter().fold(0u128, |acc, p| (acc << 32) | u128::from(*p as u32))
}

#[cfg(test)]
mod tests {
    #[test]
    fn uuid_from_ints() {
        assert_eq!(super::uuid([0, 0, 0, 1]), 1);
        assert_eq!(super::uuid([-1, 0, 0, 0]), 0xFFFF_FFFFu128 << 96);
    }
}
