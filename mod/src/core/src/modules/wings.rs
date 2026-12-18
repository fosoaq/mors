//! Wings: wings on the player's back (a pair drawn on the body, flapping). Two designs built of
//! boxes, "Feathers" (rows of feathers shortening to the tip) and "Bat" (a bony sail); the colour
//! tints a white wool texture. Drawn by an entity layer (lib.rs `wings_layer`), so every player in
//! view can wear them.

use crate::{
    module::{Category, Info},
    registry::Registry,
    setting::Setting,
};

pub const ID: &str = "wings";

pub fn info() -> Info {
    Info::new(ID, "Wings", Category::Render, "Wings on the back, which flap.")
        .setting(Setting::choice("who", "Whose", &["You", "Everyone", "Others"], "You"))
        .setting(Setting::choice("style", "Style", &["Feathers", "Bat"], "Feathers"))
        .setting(Setting::color("color", "Colour", 0xf2f2ffff))
        .setting(Setting::float("size", "Size", 1.0, 0.5, 2.5, 0.05).unit("×"))
        .setting(
            Setting::float("spread", "Spread", 35.0, 0.0, 80.0, 1.0)
                .unit("°")
                .help("How far the wings are swept back."),
        )
        .setting(
            Setting::float("flap", "Flap", 12.0, 0.0, 40.0, 1.0)
                .unit("°")
                .help("How far they beat; 0 holds them still."),
        )
        .setting(Setting::float("speed", "Flap speed", 0.8, 0.1, 3.0, 0.05).unit(" Hz"))
}

/// How the wings are drawn this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub bat: bool,
    pub rgb: u32,
    pub size: f32,
    pub spread: f32,
    pub flap: f32,
    pub speed: f32,
}

/// The look for the entity (by id), if wings are on for it; `me` is the local player's id.
pub fn look(r: &Registry, id: i64, me: Option<i64>) -> Option<Look> {
    if !r.is_on(ID) || r.panicked() {
        return None;
    }
    let ours = Some(id) == me;
    let wanted = match r.choice(ID, "who") {
        "You" => ours,
        "Others" => !ours,
        _ => true,
    };
    wanted.then(|| Look {
        bat: r.choice(ID, "style") == "Bat",
        rgb: r.color(ID, "color") >> 8,
        size: r.float(ID, "size") as f32,
        spread: r.float(ID, "spread") as f32,
        flap: r.float(ID, "flap") as f32,
        speed: r.float(ID, "speed") as f32,
    })
}

/// The beat at `ticks` of the entity's age: -1 to 1.
pub fn beat(ticks: f32, speed: f32) -> f32 {
    (ticks / 20.0 * speed * std::f32::consts::TAU).sin()
}

/// One box of a wing, on the right side (+x), in texels from the shoulder: the end along x, the
/// row's top and bottom, its thickness, and whether it is a bone (drawn darker).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub length: f32,
    pub top: f32,
    pub bottom: f32,
    pub thick: f32,
    pub bone: bool,
}

/// The boxes of a wing for the design, before the size is applied.
pub fn pieces(bat: bool) -> Vec<Piece> {
    let mut out = Vec::new();
    if bat {
        // Three bones fanning down, a sail of thin rows between them and the edge scalloped.
        for i in 0..14 {
            let t = i as f32 / 13.0;
            let scallop = 2.5 * (t * std::f32::consts::PI * 3.0).sin().abs();
            out.push(Piece {
                length: 20.0 - 12.0 * t - scallop,
                top: -(i as f32),
                bottom: -(i as f32) - 1.0,
                thick: 0.5,
                bone: false,
            });
        }
        out.push(Piece { length: 22.0, top: 0.0, bottom: -1.0, thick: 1.0, bone: true });
        out.push(Piece { length: 15.0, top: -5.0, bottom: -6.0, thick: 1.0, bone: true });
        out.push(Piece { length: 9.0, top: -10.0, bottom: -11.0, thick: 1.0, bone: true });
    } else {
        for (i, length) in [18.0, 16.5, 15.0, 13.0, 11.0, 8.5].into_iter().enumerate() {
            let top = -(i as f32) * 2.6;
            out.push(Piece { length, top, bottom: top - 2.8, thick: 1.0, bone: false });
        }
    }
    out
}

/// A tint 0xRRGGBB darkened to `k` of itself.
pub fn dim(rgb: u32, k: f32) -> u32 {
    let c = |s: u32| ((((rgb >> s) & 0xff) as f32 * k) as u32).min(255) << s;
    c(16) | c(8) | c(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn feathers_shorten_toward_the_tip() {
        let p = pieces(false);
        assert!(p.windows(2).all(|w| w[0].length > w[1].length && w[0].bottom > w[1].bottom));
    }
    #[test]
    fn bat_has_three_bones() {
        assert_eq!(pieces(true).iter().filter(|p| p.bone).count(), 3);
    }
    #[test]
    fn dimming() {
        assert_eq!(dim(0xff8040, 0.5), 0x7f4020);
        assert!((beat(5.0, 1.0) - 1.0).abs() < 1e-5);
    }
}
