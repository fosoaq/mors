//! Auto Clicker: clicks for you: left and right each off, held or always, a delay each, in screens
//! or not, wait for the attack charge, only on an entity or a block.

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "auto_clicker";
pub const MODES: &[&str] = &["off", "held", "always"];

pub fn info() -> Info {
    Info::new(ID, "Auto Clicker", Category::Combat, "Clicks the attack and use buttons for you.")
        .setting(
            Setting::choice("left", "Left", MODES, "held")
                .help("Held: while you hold the button. Always: all the time."),
        )
        .setting(Setting::int("left_delay", "Left every", 2, 1, 40).unit("ticks"))
        .setting(
            Setting::bool("charge", "Wait for charge", true)
                .help("Left clicks wait until the attack is fully charged."),
        )
        .setting(Setting::choice("right", "Right", MODES, "off"))
        .setting(Setting::int("right_delay", "Right every", 4, 1, 40).unit("ticks"))
}

/// The ticks since each button's last click.
#[derive(Clone, Copy, Debug, Default)]
pub struct Clicker {
    pub left: u32,
    pub right: u32,
}

/// One button this tick: whether it clicks now. `since` counts ticks between clicks.
pub fn due(since: &mut u32, mode: &str, held: bool, delay: i64, ready: bool) -> bool {
    *since = since.saturating_add(1);
    let wants = match mode {
        "always" => true,
        "held" => held,
        _ => false,
    };
    if wants && ready && i64::from(*since) >= delay.max(1) {
        *since = 0;
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn clicks_every_delay() {
        let mut since = 0;
        let clicks: Vec<bool> = (0..6).map(|_| super::due(&mut since, "always", false, 2, true)).collect();
        assert_eq!(clicks, [false, true, false, true, false, true]);
        assert!(!super::due(&mut since, "held", false, 1, true));
        assert!(!super::due(&mut since, "off", true, 1, true));
        assert!(!super::due(&mut since, "always", true, 1, false));
    }
}
