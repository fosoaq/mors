//! Extended Firework: a rocket pulls you along faster while you glide (the boost's three numbers,
//! Normal = 0.1, 1.65, 0.5 against vanilla's 0.1, 1.5, 0.5).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "extended_firework";

pub fn info() -> Info {
    Info::new(ID, "Extended Firework", Category::Movement, "Rockets push your elytra flight harder.")
        .setting(
            Setting::float("speed", "Speed", 1.65, 1.5, 4.0, 0.05)
                .help("The speed a rocket pulls toward (vanilla 1.5)."),
        )
        .setting(
            Setting::float("push", "Push", 0.1, 0.0, 1.0, 0.05).help("Added along the look each tick (vanilla 0.1)."),
        )
        .setting(Setting::float("pull", "Pull", 0.5, 0.1, 1.0, 0.05).help("How fast it gets there (vanilla 0.5)."))
}

/// The velocity before vanilla's boost, from the one after it (`v = m + l·0.1 + (l·1.5 − m)·0.5`).
pub fn before(v: f64, look: f64) -> f64 {
    (v - look * 0.85) * 2.0
}

/// The boost with these numbers.
pub fn boosted(m: f64, look: f64, push: f64, speed: f64, pull: f64) -> f64 {
    m + look * push + (look * speed - m) * pull
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undoes_vanilla() {
        let (m, l) = (0.7, 0.6);
        let v = boosted(m, l, 0.1, 1.5, 0.5);
        assert!((before(v, l) - m).abs() < 1e-12);
    }
}
