//! Base Guard: a player who is not a friend comes near; told, and optionally the game leaves.

use crate::{
    module::{Category, Info},
    setting::Setting,
};
use std::collections::BTreeSet;

pub const ID: &str = "base_guard";

pub fn info() -> Info {
    Info::new(ID, "Base Guard", Category::Server, "Tells when a player who is not a friend comes near.")
        .setting(Setting::float("range", "Range", 64.0, 8.0, 256.0, 8.0).unit(" m"))
        .setting(Setting::bool("leave", "Leave the server", false).help("Disconnects at once."))
        .setting(Setting::bool("sound", "Sound", true))
}

/// Who was near at the last look.
#[derive(Default)]
pub struct Guard {
    near: BTreeSet<String>,
}

impl Guard {
    /// Players in sight (name, distance) who are not friends: those newly within `range`.
    pub fn look(&mut self, strangers: &[(String, f64)], range: f64) -> Vec<(String, f64)> {
        let now: BTreeSet<String> = strangers.iter().filter(|(_, d)| *d <= range).map(|(n, _)| n.clone()).collect();
        let new = strangers.iter().filter(|(n, d)| *d <= range && !self.near.contains(n)).cloned().collect();
        self.near = now;
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn once_per_coming_near() {
        let mut g = Guard::default();
        assert_eq!(g.look(&[("Bob".into(), 100.0)], 64.0), vec![]);
        assert_eq!(g.look(&[("Bob".into(), 50.0)], 64.0), vec![("Bob".to_string(), 50.0)]);
        assert_eq!(g.look(&[("Bob".into(), 40.0)], 64.0), vec![]);
        assert_eq!(g.look(&[], 64.0), vec![]);
        assert_eq!(g.look(&[("Bob".into(), 10.0)], 64.0).len(), 1);
    }
}
