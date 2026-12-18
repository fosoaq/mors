//! No Web: cobwebs (and, if chosen, sweet berry bushes and powder snow) no longer hold you back:
//! the web's slowdown never applies.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "no_web";

pub fn info() -> Info {
    Info::new(ID, "No Web", Category::Movement, "Cobwebs don't slow you down.")
        .setting(Setting::bool("cobwebs", "Cobwebs", true))
        .setting(
            Setting::bool("berry_bushes", "Berry bushes", false)
                .help("Sweet berry bushes don't slow you (they still prick)."),
        )
        .setting(
            Setting::bool("powder_snow", "Powder snow", false)
                .help("Powder snow doesn't slow you (you still sink and freeze)."),
        )
}

/// What slowed the player, told by the slowdown `Player.makeStuckInBlock` was given (its y).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stuck {
    BerryBush,
    PowderSnow,
    Other,
}

pub fn stuck_by(multiplier_y: f64) -> Stuck {
    if (multiplier_y - 0.75).abs() < 1e-9 {
        Stuck::BerryBush
    } else if (multiplier_y - 1.5).abs() < 1e-9 {
        Stuck::PowderSnow
    } else {
        Stuck::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slowdowns_are_told_apart() {
        assert_eq!(stuck_by(0.75), Stuck::BerryBush);
        assert_eq!(stuck_by(1.5), Stuck::PowderSnow);
        assert_eq!(stuck_by(f64::from(0.05_f32)), Stuck::Other);
    }
}
