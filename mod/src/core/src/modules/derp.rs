//! Derp: the server (and everyone else) sees your head spin, jerk or hang upside down; your own
//! camera stays (yaw Static/Offset/Random/Jitter/Spinny, pitch Static/Offset/Random, headless);
//! the look goes out in the move packets only (`mors_net::rewrite`).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "derp";
pub const YAWS: &[&str] = &["off", "spin", "random", "jitter", "backwards"];
pub const PITCHES: &[&str] = &["off", "down", "up", "random", "headless"];

pub fn info() -> Info {
    Info::new(ID, "Derp", Category::Player, "Spins and jerks your head for everyone else.")
        .setting(Setting::choice("yaw", "Yaw", YAWS, "spin"))
        .setting(Setting::int("speed", "Spin speed", 30, 1, 90).unit("°/tick").shown_when("yaw", &["spin"]))
        .setting(Setting::int("jitter", "Jitter", 90, 5, 180).unit("°").shown_when("yaw", &["jitter"]))
        .setting(Setting::choice("pitch", "Pitch", PITCHES, "off"))
}

/// The yaw and pitch to send on tick `t`, the player's own being `yaw`, `pitch`. `None` for both
/// off. `spun`: Spin's yaw last tick.
#[allow(
    clippy::too_many_arguments,
    reason = "a pure function over independent values; a parameter struct would only add noise"
)]
pub fn look(
    yaw_mode: &str,
    pitch_mode: &str,
    t: u64,
    speed: f32,
    jitter: f32,
    yaw: f32,
    pitch: f32,
    spun: f32,
) -> Option<(f32, f32)> {
    if yaw_mode == "off" && pitch_mode == "off" {
        return None;
    }
    let r1 = unit(t, 1);
    let r2 = unit(t, 2);
    let y = match yaw_mode {
        "spin" => wrap(spun + speed),
        "random" => r1 * 360.0 - 180.0,
        "jitter" => wrap(yaw + if t.is_multiple_of(2) { jitter } else { -jitter }),
        "backwards" => wrap(yaw + 180.0),
        _ => yaw,
    };
    let p = match pitch_mode {
        "down" => 90.0,
        "up" => -90.0,
        "random" => r2 * 180.0 - 90.0,
        // Out of the vanilla range: the head hangs upside down on other clients.
        "headless" => 180.0,
        _ => pitch,
    };
    Some((y, p))
}

/// A number in 0..1 from the tick (splitmix64): no random source in the crate.
fn unit(t: u64, salt: u64) -> f32 {
    let mut z = t.wrapping_mul(0x9E37_79B9_7F4A_7C15).wrapping_add(salt.wrapping_mul(0xBF58_476D_1CE4_E5B9));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 40) as f32 / (1u64 << 24) as f32
}

fn wrap(a: f32) -> f32 {
    let mut a = a % 360.0;
    if a >= 180.0 {
        a -= 360.0;
    } else if a < -180.0 {
        a += 360.0;
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spin_turns_by_its_speed_and_wraps() {
        assert_eq!(look("spin", "off", 0, 30.0, 0.0, 0.0, 10.0, 170.0), Some((-160.0, 10.0)));
    }

    #[test]
    fn off_sends_nothing_and_pitch_modes_reach_their_ends() {
        assert_eq!(look("off", "off", 5, 30.0, 0.0, 0.0, 0.0, 0.0), None);
        assert_eq!(look("off", "down", 5, 30.0, 0.0, 12.0, 0.0, 0.0), Some((12.0, 90.0)));
        assert_eq!(look("backwards", "up", 5, 30.0, 0.0, 10.0, 0.0, 0.0), Some((-170.0, -90.0)));
    }

    #[test]
    fn random_stays_in_range() {
        for t in 0..500 {
            let (y, p) = look("random", "random", t, 0.0, 0.0, 0.0, 0.0, 0.0).unwrap();
            assert!((-180.0..180.0).contains(&y) && (-90.0..=90.0).contains(&p));
        }
    }
}
