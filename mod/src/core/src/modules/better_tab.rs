//! Better Tab: the ping as a coloured number of milliseconds, and player heads, which the game itself
//! draws only for servers that check accounts. More rows and friends highlighted wait for a hook.

use crate::{
    module::{Category, Info},
    setting::Setting,
};
use std::collections::HashMap;

pub const ID: &str = "better_tab";

/// Last known positive latency per player UUID, so a server or plugin packet that carries `0`
/// (e.g. a display-name refresh or an out-of-order update before `ADD_PLAYER`) never wipes a
/// player's real ping back to `–`.
#[derive(Clone, Debug, Default)]
pub struct TabPings {
    known: HashMap<u128, i32>,
}

impl TabPings {
    pub fn record(&mut self, uuid: u128, latency_ms: i32) {
        if latency_ms > 0 {
            self.known.insert(uuid, latency_ms);
        }
    }

    pub fn remove(&mut self, uuid: u128) {
        self.known.remove(&uuid);
    }

    pub fn clear(&mut self) {
        self.known.clear();
    }

    pub fn resolve(&self, uuid: u128, live_ms: i32, own_ping: Option<(u128, u32)>) -> i32 {
        if live_ms > 0 {
            return live_ms;
        }
        if let Some(&cached) = self.known.get(&uuid).filter(|&&ms| ms > 0) {
            return cached;
        }
        if let Some((_, ms)) = own_ping.filter(|(of, ms)| *of == uuid && *ms > 0) {
            return ms as i32;
        }
        live_ms
    }
}

pub fn info() -> Info {
    Info::new(ID, "Better Tab", Category::Client, "Shows ping numbers and player heads in the player list.")
        .safe()
        .setting(Setting::bool("ping", "Ping numbers", true))
        .setting(Setting::bool("heads", "Player heads", true))
}

/// Where a text `width` wide starts so that it ends at the right edge of `bounds`, the latency column
/// as `[left, top, right, bottom]`.
pub fn place(bounds: [i32; 4], width: f32) -> [f32; 2] {
    [bounds[2] as f32 - width, bounds[1] as f32]
}

/// The ping's text and colour (ARGB): green to red.
pub fn ping(ms: i32) -> (String, u32) {
    let color = match ms {
        // Zero: the server has not measured it yet.
        i32::MIN..=0 => 0xff8a8a8a,
        1..=80 => 0xff5dff8a,
        81..=150 => 0xffd8e04a,
        151..=300 => 0xffffa040,
        _ => 0xffff5d5d,
    };
    let text = if ms <= 0 { "–".to_owned() } else { format!("{ms}ms") };
    (text, color)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_number_ends_at_the_columns_right_edge() {
        assert_eq!(super::place([200, 50, 236, 58], 24.0), [212.0, 50.0]);
    }

    #[test]
    fn colours() {
        assert_eq!(super::ping(40).0, "40ms");
        assert_eq!(super::ping(40).1, 0xff5dff8a);
        assert_eq!(super::ping(500).1, 0xffff5d5d);
        assert_eq!([super::ping(-1).0, super::ping(0).0], ["–", "–"]);
    }
}
