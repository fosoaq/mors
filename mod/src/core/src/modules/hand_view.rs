//! Hand View: where and how big your hands are drawn in first person (per hand position, rotation
//! and scale, swing and swap animations).

use crate::{
    module::{Category, Info},
    registry::Registry,
    setting::Setting,
};

pub const ID: &str = "hand_view";

fn hand(info: Info, p: &'static str, group: &'static str) -> Info {
    let ids: [&'static str; 7] = match p {
        "main" => ["main_x", "main_y", "main_z", "main_pitch", "main_yaw", "main_roll", "main_scale"],
        _ => ["off_x", "off_y", "off_z", "off_pitch", "off_yaw", "off_roll", "off_scale"],
    };
    info.setting(Setting::float(ids[0], "X", 0.0, -1.0, 1.0, 0.01).group(group))
        .setting(Setting::float(ids[1], "Y", 0.0, -1.0, 1.0, 0.01).group(group))
        .setting(Setting::float(ids[2], "Z", 0.0, -1.0, 1.0, 0.01).group(group))
        .setting(Setting::float(ids[3], "Pitch", 0.0, -180.0, 180.0, 1.0).unit("°").group(group))
        .setting(Setting::float(ids[4], "Yaw", 0.0, -180.0, 180.0, 1.0).unit("°").group(group))
        .setting(Setting::float(ids[5], "Roll", 0.0, -180.0, 180.0, 1.0).unit("°").group(group))
        .setting(Setting::float(ids[6], "Scale", 1.0, 0.1, 3.0, 0.05).group(group))
}

pub fn info() -> Info {
    let i = Info::new(ID, "Hand View", Category::Render, "Moves, turns and scales your hands in first person.")
        .setting(Setting::bool("swing", "Swing animation", true))
        .setting(Setting::bool("swap", "Swap animation", true).help("The hand dipping as the held item changes."));
    hand(hand(i, "main", "Main hand"), "off", "Off hand")
}

/// How one hand is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub translation: [f32; 3],
    pub rotation: [f32; 3],
    pub scale: f32,
    pub swing: bool,
    pub swap: bool,
}

/// The pose for the main hand (or the off hand), while Hand View is on.
pub fn pose(r: &Registry, main: bool) -> Option<Pose> {
    if !r.is_on(ID) || r.panicked() {
        return None;
    }
    let p = if main { "main_" } else { "off_" };
    let f = |s: &str| r.float(ID, &format!("{p}{s}")) as f32;
    Some(Pose {
        translation: [f("x"), f("y"), f("z")],
        rotation: [f("pitch"), f("yaw"), f("roll")],
        scale: f("scale"),
        swing: r.bool(ID, "swing"),
        swap: r.bool(ID, "swap"),
    })
}
