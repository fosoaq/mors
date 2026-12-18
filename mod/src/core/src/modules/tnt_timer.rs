//! TNT Timer: the seconds left over every lit TNT (scale, box).

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Label, Scene, Shape, argb},
    setting::Setting,
};

pub const ID: &str = "tnt_timer";

pub fn info() -> Info {
    Info::new(ID, "TNT Timer", Category::Render, "Shows the seconds left over lit TNT.")
        .setting(Setting::float("range", "Range", 64.0, 8.0, 256.0, 8.0).unit("blocks"))
        .setting(Setting::bool("box", "Box", true))
}

/// The colour for `ticks` left: green far, red near.
pub fn color(ticks: u32) -> u32 {
    match ticks {
        0..=20 => 0xFF5555FF,
        21..=40 => 0xFFAA00FF,
        _ => 0x55FF55FF,
    }
}

pub fn draw(r: &Registry, tnts: &[([f64; 3], u32)], eye: [f64; 3], scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let range = r.float(ID, "range");
    let boxed = r.bool(ID, "box");
    for &(p, fuse) in tnts {
        if ((p[0] - eye[0]).powi(2) + (p[1] - eye[1]).powi(2) + (p[2] - eye[2]).powi(2)).sqrt() > range {
            continue;
        }
        let c = color(fuse);
        if boxed {
            scene.add(
                Shape::Outline {
                    min: [p[0] - 0.49, p[1], p[2] - 0.49],
                    max: [p[0] + 0.49, p[1] + 0.98, p[2] + 0.49],
                    color: argb(c, Some(0xff)),
                    width: 1.5,
                },
                true,
            );
        }
        let text = format!("{:.1}s", f64::from(fuse) / 20.0);
        scene.labels.push(Label {
            at: [p[0], p[1] + 1.3, p[2]],
            lines: vec![(text, argb(c, Some(0xff)))],
            background: true,
            scale: 1.0,
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn colours() {
        assert_eq!(super::color(10), 0xFF5555FF);
        assert_eq!(super::color(80), 0x55FF55FF);
    }
}
