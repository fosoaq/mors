//! Hit Sound: a sound of your choice when your hit lands (sound, volume, pitch, variation, a
//! minimum gap, only hits the server confirmed, the game's own hit sounds muted); the sounds are
//! Mors' own, synthesized (`mod/tools/hit_sounds.py`), and the game's experience orb.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "hit_sound";

/// The choices and the sound event each plays.
pub const SOUNDS: &[(&str, &str)] = &[
    ("Morse", "mors:hit.morse"),
    ("Click", "mors:hit.click"),
    ("Tap", "mors:hit.tap"),
    ("Pop", "mors:hit.pop"),
    ("Glass", "mors:hit.glass"),
    ("Wood", "mors:hit.wood"),
    ("Experience", "minecraft:entity.experience_orb.pickup"),
];

/// How long a hit waits for the server to say it hurt (ms).
pub const CONFIRM_MS: u64 = 1500;

pub fn info() -> Info {
    let names: &'static [&'static str] = &["Morse", "Click", "Tap", "Pop", "Glass", "Wood", "Experience"];
    Info::new(ID, "Hit Sound", Category::Render, "Plays a sound when your hit lands.")
        .setting(Setting::choice("sound", "Sound", names, "Morse"))
        .setting(Setting::int("volume", "Volume", 80, 0, 200).unit(" %"))
        .setting(Setting::float("pitch", "Pitch", 1.0, 0.5, 2.0, 0.05))
        .setting(
            Setting::float("variation", "Variation", 0.08, 0.0, 0.5, 0.01)
                .help("Each hit's pitch differs by up to this."),
        )
        .setting(Setting::bool("confirmed", "Only landed hits", true).help("Waits for the server to say the hit hurt."))
        .setting(Setting::int("gap", "Least gap", 40, 0, 500).unit(" ms"))
        .setting(Setting::bool("mute", "Mute the game's hit sounds", false))
}

/// The sound event of a choice.
pub fn event(choice: &str) -> &'static str {
    SOUNDS.iter().find(|(n, _)| *n == choice).map_or(SOUNDS[0].1, |(_, e)| e)
}

/// The game's own sounds of a player's hit, which `mute` silences.
pub fn vanilla_hit(sound: &str) -> bool {
    sound.starts_with("minecraft:entity.player.attack.")
}

#[derive(Default)]
pub struct State {
    /// Hits waiting for the server: entity and when (ms).
    pending: Vec<(u32, u64)>,
    last_ms: Option<u64>,
}

impl State {
    /// The player hit `id`. True: play now (no confirmation wanted).
    pub fn attacked(&mut self, id: u32, now_ms: u64, confirmed: bool) -> bool {
        if !confirmed {
            return true;
        }
        self.pending.retain(|&(e, at)| e != id && now_ms.saturating_sub(at) <= CONFIRM_MS);
        self.pending.push((id, now_ms));
        if self.pending.len() > 8 {
            self.pending.remove(0);
        }
        false
    }

    /// The server says `id` was hurt. True: one of our hits landed.
    pub fn hurt(&mut self, id: u32, now_ms: u64) -> bool {
        let before = self.pending.len();
        self.pending.retain(|&(e, at)| !(e == id && now_ms.saturating_sub(at) <= CONFIRM_MS));
        before != self.pending.len()
    }

    /// Whether a sound may play now, `gap_ms` after the last; noted if so.
    pub fn may_play(&mut self, now_ms: u64, gap_ms: u64) -> bool {
        if self.last_ms.is_some_and(|l| now_ms.saturating_sub(l) < gap_ms) {
            return false;
        }
        self.last_ms = Some(now_ms);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landed_hits_wait_for_the_server() {
        let mut s = State::default();
        assert!(s.attacked(3, 0, false), "unconfirmed: at once");
        assert!(!s.attacked(3, 0, true));
        assert!(!s.hurt(4, 100), "someone else's hurt");
        assert!(s.hurt(3, 100));
        assert!(!s.hurt(3, 150), "one sound per hit");
        s.attacked(5, 0, true);
        assert!(!s.hurt(5, 2000), "too late");
    }

    #[test]
    fn sounds_keep_their_gap() {
        let mut s = State::default();
        assert!(s.may_play(0, 40));
        assert!(!s.may_play(20, 40));
        assert!(s.may_play(45, 40));
        assert_eq!(event("Glass"), "mors:hit.glass");
        assert_eq!(event("nothing"), "mors:hit.morse");
        assert!(vanilla_hit("minecraft:entity.player.attack.crit"));
    }
}
