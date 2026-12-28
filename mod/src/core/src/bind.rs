//! Key binds. Keys are kept as the game names them (`key.keyboard.right.shift`, `key.mouse.4`):
//! the physical key, whatever the keyboard layout. People type short names (`rshift`, `mouse4`).

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BindMode {
    /// A press turns the module on or off.
    #[default]
    Toggle,
    /// On while the key is held.
    Hold,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Bind {
    pub key: Option<String>,
    pub mode: BindMode,
}

impl Bind {
    pub fn none() -> Bind {
        Bind::default()
    }

    pub fn show(&self) -> String {
        match &self.key {
            None => "none".into(),
            Some(key) => match self.mode {
                BindMode::Toggle => short(key),
                BindMode::Hold => format!("{} (hold)", short(key)),
            },
        }
    }

    /// As the menus show it: `R Shift`, `Mouse 4 (hold)`, `None`.
    pub fn label(&self) -> String {
        match &self.key {
            None => crate::lang::tr("None").into_owned(),
            Some(key) => match self.mode {
                BindMode::Toggle => label(key),
                BindMode::Hold => crate::lang::trf("{key} (hold)", &[("key", &label(key))]),
            },
        }
    }
}

/// Short names for the keys whose vanilla names are long, both ways.
const NAMED: &[(&str, &str)] = &[
    ("rshift", "key.keyboard.right.shift"),
    ("lshift", "key.keyboard.left.shift"),
    ("rctrl", "key.keyboard.right.control"),
    ("lctrl", "key.keyboard.left.control"),
    ("ralt", "key.keyboard.right.alt"),
    ("lalt", "key.keyboard.left.alt"),
    ("rcmd", "key.keyboard.right.win"),
    ("lcmd", "key.keyboard.left.win"),
    ("space", "key.keyboard.space"),
    ("tab", "key.keyboard.tab"),
    ("enter", "key.keyboard.enter"),
    ("backspace", "key.keyboard.backspace"),
    ("capslock", "key.keyboard.caps.lock"),
    ("grave", "key.keyboard.grave.accent"),
    ("`", "key.keyboard.grave.accent"),
    ("minus", "key.keyboard.minus"),
    ("equal", "key.keyboard.equal"),
    ("lbracket", "key.keyboard.left.bracket"),
    ("rbracket", "key.keyboard.right.bracket"),
    ("backslash", "key.keyboard.backslash"),
    ("semicolon", "key.keyboard.semicolon"),
    ("apostrophe", "key.keyboard.apostrophe"),
    ("comma", "key.keyboard.comma"),
    ("period", "key.keyboard.period"),
    ("slash", "key.keyboard.slash"),
    ("insert", "key.keyboard.insert"),
    ("delete", "key.keyboard.delete"),
    ("home", "key.keyboard.home"),
    ("end", "key.keyboard.end"),
    ("pageup", "key.keyboard.page.up"),
    ("pagedown", "key.keyboard.page.down"),
    ("up", "key.keyboard.up"),
    ("down", "key.keyboard.down"),
    ("left", "key.keyboard.left"),
    ("right", "key.keyboard.right"),
    ("mouse1", "key.mouse.left"),
    ("mouse2", "key.mouse.right"),
    ("mouse3", "key.mouse.middle"),
];

/// The game's name for what someone typed: `r`, `F6`, `rshift`, `mouse4`, `kp5`, or a full
/// `key.…` name as it is.
pub fn key(text: &str) -> Option<String> {
    let t = text.trim().to_ascii_lowercase();
    if t.is_empty() {
        return None;
    }
    if t.starts_with("key.keyboard.") || t.starts_with("key.mouse.") {
        return Some(t);
    }
    if let Some((_, full)) = NAMED.iter().find(|(s, _)| *s == t) {
        return Some(full.to_string());
    }
    if t.len() == 1 && t.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Some(format!("key.keyboard.{t}"));
    }
    if let Some(n) = t.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()).filter(|n| (1..=25).contains(n)) {
        return Some(format!("key.keyboard.f{n}"));
    }
    if let Some(n) = t.strip_prefix("mouse").and_then(|n| n.parse::<u8>().ok()).filter(|n| (4..=8).contains(n)) {
        return Some(format!("key.mouse.{n}"));
    }
    if let Some(n) = t.strip_prefix("kp").and_then(|n| n.parse::<u8>().ok()).filter(|n| *n <= 9) {
        return Some(format!("key.keyboard.keypad.{n}"));
    }
    None
}

/// A key's name for people to read: `R Shift`, `Mouse 4`, `Num 5`, `F6`, `Page up`. Commands and
/// files keep `short`'s names.
pub fn label(full: &str) -> String {
    let s = short(full);
    let side = |rest: &str, name: &str| -> Option<String> {
        s.strip_prefix(rest).filter(|k| *k == name).map(|_| format!("{} {}", rest.to_ascii_uppercase(), cap(name)))
    };
    for name in ["shift", "ctrl", "alt", "cmd"] {
        if let Some(l) = side("r", name).or_else(|| side("l", name)) {
            return l;
        }
    }
    if let Some(n) = s.strip_prefix("mouse") {
        return match n {
            "1" => crate::lang::tr("Left click").into_owned(),
            "2" => crate::lang::tr("Right click").into_owned(),
            "3" => crate::lang::tr("Middle click").into_owned(),
            n => crate::lang::trf("Mouse {n}", &[("n", n)]),
        };
    }
    if let Some(n) = s.strip_prefix("kp") {
        return format!("Num {n}");
    }
    match s.as_str() {
        "pageup" => "Page up".into(),
        "pagedown" => "Page down".into(),
        "capslock" => "Caps lock".into(),
        "lbracket" => "[".into(),
        "rbracket" => "]".into(),
        "grave" => "`".into(),
        "minus" => "-".into(),
        "equal" => "=".into(),
        "backslash" => "\\".into(),
        "semicolon" => ";".into(),
        "apostrophe" => "'".into(),
        "comma" => ",".into(),
        "period" => ".".into(),
        "slash" => "/".into(),
        s if s.len() == 1 || (s.starts_with('f') && s[1..].parse::<u8>().is_ok()) => s.to_ascii_uppercase(),
        s => cap(&s.replace('.', " ")),
    }
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// The name to show for a game key name.
pub fn short(full: &str) -> String {
    if let Some((s, _)) = NAMED.iter().find(|(_, f)| *f == full) {
        return s.to_string();
    }
    if let Some(button) = full.strip_prefix("key.mouse.") {
        return format!("mouse{button}");
    }
    full.trim_start_matches("key.keyboard.").replace("keypad.", "kp")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_names_become_the_games_and_back() {
        assert_eq!(key("R").as_deref(), Some("key.keyboard.r"));
        assert_eq!(key("rshift").as_deref(), Some("key.keyboard.right.shift"));
        assert_eq!(key("F6").as_deref(), Some("key.keyboard.f6"));
        assert_eq!(key("mouse4").as_deref(), Some("key.mouse.4"));
        assert_eq!(key("kp5").as_deref(), Some("key.keyboard.keypad.5"));
        assert_eq!(key("key.keyboard.x").as_deref(), Some("key.keyboard.x"));
        assert_eq!(key("f99"), None);
        assert_eq!(key("nonsense"), None);
        assert_eq!(short("key.keyboard.right.shift"), "rshift");
        assert_eq!(label("key.keyboard.right.shift"), "R Shift");
        assert_eq!(label("key.mouse.4"), "Mouse 4");
        assert_eq!(label("key.keyboard.keypad.5"), "Num 5");
        assert_eq!(label("key.keyboard.f6"), "F6");
        assert_eq!(label("key.keyboard.r"), "R");
        assert_eq!(label("key.keyboard.space"), "Space");
        assert_eq!(label("key.keyboard.tab"), "Tab");
        assert_eq!(label("key.keyboard.f12"), "F12");
        assert_eq!(label("key.keyboard.page.up"), "Page up");
        assert_eq!(short("key.keyboard.r"), "r");
        assert_eq!(short("key.mouse.4"), "mouse4");
        assert_eq!(short("key.keyboard.keypad.5"), "kp5");
        let hold = Bind { key: key("c"), mode: BindMode::Hold };
        assert_eq!(hold.show(), "c (hold)");
    }
}
