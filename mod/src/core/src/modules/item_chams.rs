//! Item Chams: the items players hold (and, if asked, wear) are drawn in a colour of your
//! choice, or a rainbow, through `render_worn_equipment`'s tint. A tint multiplies, so a dark
//! item stays dark.

use crate::{
    module::{Category, Info},
    registry::Registry,
    setting::Setting,
};

pub const ID: &str = "item_chams";

pub fn info() -> Info {
    Info::new(ID, "Item Chams", Category::Render, "Draws the items players hold in a colour.")
        .setting(Setting::choice("who", "Whose", &["Everyone", "You", "Others"], "Everyone"))
        .setting(Setting::choice("what", "What", &["Held items", "Armour", "Held items and armour"], "Held items"))
        .setting(Setting::choice("mode", "Colour", &["Fixed", "Rainbow", "Pulse"], "Fixed"))
        .setting(Setting::color("color", "Colour", 0xff4d6dff))
        .setting(Setting::float("speed", "Speed", 0.5, 0.1, 3.0, 0.05).unit(" Hz").help("Rainbow and pulse."))
}

/// What to tint: (held, armour).
pub fn targets(r: &Registry) -> (bool, bool) {
    match r.choice(ID, "what") {
        "Armour" => (false, true),
        "Held items and armour" => (true, true),
        _ => (true, false),
    }
}

/// Whether the entity (by id) is one to tint, with `me` the local player's id.
pub fn wants(r: &Registry, id: i64, me: Option<i64>) -> bool {
    match r.choice(ID, "who") {
        "You" => Some(id) == me,
        "Others" => Some(id) != me,
        _ => true,
    }
}

/// The tint, 0xRRGGBB, at `seconds`.
pub fn colour(r: &Registry, seconds: f64) -> u32 {
    let base = r.color(ID, "color") >> 8;
    let speed = r.float(ID, "speed");
    match r.choice(ID, "mode") {
        "Rainbow" => hue((seconds * speed).fract()),
        "Pulse" => {
            let k = 0.35 + 0.65 * (0.5 + 0.5 * (seconds * speed * std::f64::consts::TAU).sin());
            let c = |s: u32| ((((base >> s) & 0xff) as f64 * k) as u32).min(255) << s;
            c(16) | c(8) | c(0)
        }
        _ => base,
    }
}

/// A fully saturated colour at `h` (0 to 1).
pub fn hue(h: f64) -> u32 {
    let x = h * 6.0;
    let f = x.fract();
    let (r, g, b) = match x as u32 % 6 {
        0 => (1.0, f, 0.0),
        1 => (1.0 - f, 1.0, 0.0),
        2 => (0.0, 1.0, f),
        3 => (0.0, 1.0 - f, 1.0),
        4 => (f, 0.0, 1.0),
        _ => (1.0, 0.0, 1.0 - f),
    };
    let c = |v: f64| ((v * 255.0).round() as u32).min(255);
    c(r) << 16 | c(g) << 8 | c(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hue_corners() {
        assert_eq!(hue(0.0), 0xff0000);
        assert_eq!(hue(1.0 / 3.0), 0x00ff00);
        assert_eq!(hue(2.0 / 3.0), 0x0000ff);
    }
}
