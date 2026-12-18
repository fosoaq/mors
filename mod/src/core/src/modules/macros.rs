//! Macros: a key sends a chat line or command; entries are `key=line` (`g=/home`, `h=/spawn`).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "macros";

pub fn info() -> Info {
    Info::new(ID, "Macros", Category::Client, "Sends a chat line or command when you press its key.")
        .on()
        .safe()
        .setting(Setting::list("macros", "Macros", &[]).help("key=line, as g=/home or f6=/spawn."))
}

/// The line bound to `key` (the game's key name, `key.keyboard.g`; entries name keys as binds
/// do, `g`, `f6`, `rshift`), if any.
pub fn line_for<'a>(macros: &'a [String], key: &str) -> Option<&'a str> {
    macros.iter().find_map(|m| {
        let (k, line) = m.split_once('=')?;
        let k = k.trim().to_ascii_lowercase();
        let full = crate::bind::key(&k).unwrap_or(k);
        (full == key && !line.trim().is_empty()).then_some(line.trim())
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn lookup() {
        let m = vec!["g=/home".to_string(), "F6 = /spawn there".to_string(), "x=".to_string()];
        assert_eq!(super::line_for(&m, "key.keyboard.g"), Some("/home"));
        assert_eq!(super::line_for(&m, "key.keyboard.f6"), Some("/spawn there"));
        assert_eq!(super::line_for(&m, "key.keyboard.x"), None);
        assert_eq!(super::line_for(&m, "key.keyboard.q"), None);
    }
}
