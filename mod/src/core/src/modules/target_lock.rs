//! Target Lock: the attacking modules keep to some players only (temporary — the players you hit
//! yourself, for a while and within a range, everyone or no one while nobody is locked — or a
//! filter of names, as a whitelist or a blacklist).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "target_lock";

pub fn info() -> Info {
    Info::new(ID, "Target Lock", Category::Combat, "Keeps the attacking modules on chosen players.")
        .setting(Setting::choice("mode", "Mode", &["temporary", "filter"], "temporary"))
        .setting(
            Setting::int("time", "Lock time", 30, 0, 120)
                .unit(" s")
                .help("How long a player you hit stays locked.")
                .shown_when("mode", &["temporary"]),
        )
        .setting(
            Setting::float("range", "Lock range", 20.0, 8.0, 40.0, 1.0)
                .unit(" m")
                .help("Farther away, the lock ends.")
                .shown_when("mode", &["temporary"]),
        )
        .setting(
            Setting::bool("none_unlocked", "No one while unlocked", false)
                .help("Off: everyone is a target until you hit someone.")
                .shown_when("mode", &["temporary"]),
        )
        .setting(Setting::list("names", "Names", &[]).shown_when("mode", &["filter"]))
        .setting(
            Setting::choice("filter", "Filter", &["whitelist", "blacklist"], "whitelist")
                .shown_when("mode", &["filter"]),
        )
}

/// Players locked on: entity id and until when (ms).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub locked: Vec<(u32, u64)>,
}

impl State {
    pub fn lock(&mut self, id: u32, until: u64) {
        self.locked.retain(|l| l.0 != id);
        self.locked.push((id, until));
    }
}

/// Whether a filter of `names` lets `name` be a target.
pub fn passes(names: &[String], whitelist: bool, name: &str) -> bool {
    let listed = names.iter().any(|n| n.trim().eq_ignore_ascii_case(name));
    listed == whitelist
}

#[cfg(test)]
mod tests {
    #[test]
    fn filter() {
        let names = vec!["Notch".to_string()];
        assert!(super::passes(&names, true, "notch"));
        assert!(!super::passes(&names, true, "jeb_"));
        assert!(super::passes(&names, false, "jeb_"));
    }
}
