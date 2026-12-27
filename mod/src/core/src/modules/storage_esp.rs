//! Storage ESP: chests, barrels, shulker boxes and the other storage blocks in loaded chunks,
//! boxed through walls in a colour by kind, with optional tracers; chest and hopper minecarts too.
//!
//! Options: the storage list, a colour per kind, fill, tracers, a fade when near.

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape, argb},
    setting::Setting,
    world::View,
};

pub const ID: &str = "storage_esp";

/// The default list, without the decorative ones.
pub const DEFAULT_BLOCKS: &[&str] = &[
    "chest",
    "trapped_chest",
    "barrel",
    "ender_chest",
    "shulker_box",
    "hopper",
    "dispenser",
    "dropper",
    "furnace",
    "blast_furnace",
    "smoker",
    "brewing_stand",
    "crafter",
    "decorated_pot",
];

pub fn info() -> Info {
    Info::new(ID, "Storage ESP", Category::Render, "Boxes chests, barrels, shulkers and other storage through walls.")
        .safe()
        .setting(
            Setting::list("blocks", "Storage", DEFAULT_BLOCKS)
                .of(crate::setting::Ids::Blocks)
                .help("Block ids; every colour of shulker box counts as shulker_box."),
        )
        .setting(Setting::bool("carts", "Minecarts", true).help("Chest and hopper minecarts."))
        .setting(Setting::float("range", "Range", 96.0, 8.0, 256.0, 8.0).unit(" m"))
        .setting(Setting::int("fill", "Fill", 50, 0, 255).help("How opaque the sides are (0 for none)."))
        .setting(Setting::float("width", "Width", 1.5, 0.5, 4.0, 0.5))
        .setting(Setting::bool("tracers", "Tracers", false))
        .setting(
            Setting::float("fade", "Fade near", 6.0, 0.0, 16.0, 1.0).unit(" m").help("Closer than this it fades out."),
        )
        .setting(Setting::color("chest", "Chest", 0xffa000ff).group("Colours"))
        .setting(Setting::color("trapped", "Trapped chest", 0xff2020ff).group("Colours"))
        .setting(Setting::color("ender", "Ender chest", 0x7800ffff).group("Colours"))
        .setting(Setting::color("barrel", "Barrel", 0xffa000ff).group("Colours"))
        .setting(Setting::color("shulker", "Shulker box", 0xb766ffff).group("Colours"))
        .setting(Setting::color("hopper", "Hopper", 0x7c8affff).group("Colours"))
        .setting(Setting::color("dispenser", "Dispenser", 0xb04848ff).group("Colours"))
        .setting(Setting::color("furnace", "Furnace", 0xccb266ff).group("Colours"))
        .setting(Setting::color("other", "Other", 0x8c8c8cff).group("Colours"))
}

/// A storage block (by its block id) or a minecart (`minecraft:chest_minecart`).
#[derive(Clone, Debug, PartialEq)]
pub struct Storage {
    pub id: String,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Storage {
    /// A block's box, a sixteenth in on each side as chests are.
    pub fn block(id: &str, pos: [i32; 3]) -> Storage {
        let inset = 1.0 / 16.0;
        let p = pos.map(f64::from);
        Storage {
            id: id.to_owned(),
            min: [p[0] + inset, p[1], p[2] + inset],
            max: [p[0] + 1.0 - inset, p[1] + 0.875, p[2] + 1.0 - inset],
        }
    }
}

/// The list's name for a block id: every shulker box colour is `shulker_box`.
pub fn kind(id: &str) -> &str {
    let path = id.strip_prefix("minecraft:").unwrap_or(id);
    if path.ends_with("shulker_box") { "shulker_box" } else { path }
}

/// The colour setting for a kind (minecarts take their block's).
fn colour_key(kind: &str) -> &'static str {
    match kind {
        "chest" | "chest_minecart" => "chest",
        "trapped_chest" => "trapped",
        "ender_chest" => "ender",
        "barrel" => "barrel",
        "shulker_box" => "shulker",
        "hopper" | "hopper_minecart" => "hopper",
        "dispenser" | "dropper" => "dispenser",
        "furnace" | "blast_furnace" | "smoker" | "brewing_stand" => "furnace",
        _ => "other",
    }
}

/// Whether a block of `id` is one the list holds.
pub fn wanted(r: &Registry, id: &str) -> bool {
    let k = kind(id);
    r.list(ID, "blocks").iter().any(|b| kind(b) == k)
}

pub fn draw(r: &Registry, storages: &[Storage], view: &View, scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let range = r.float(ID, "range");
    let fill = r.int(ID, "fill").clamp(0, 255) as f32;
    let width = r.float(ID, "width") as f32;
    let fade = r.float(ID, "fade");
    let tracers = r.bool(ID, "tracers");
    let f = view.forward();
    let start = [view.camera[0] + f[0], view.camera[1] + f[1], view.camera[2] + f[2]];
    for s in storages {
        let c = std::array::from_fn::<f64, 3, _>(|i| (s.min[i] + s.max[i]) / 2.0);
        let d = ((c[0] - view.camera[0]).powi(2) + (c[1] - view.camera[1]).powi(2) + (c[2] - view.camera[2]).powi(2))
            .sqrt();
        if d > range {
            continue;
        }
        let rgba = r.color(ID, colour_key(kind(&s.id)));
        let near = if fade > 0.0 { (d / fade).clamp(0.15, 1.0) as f32 } else { 1.0 };
        let line_a = ((rgba & 0xff) as f32 * near) as u8;
        scene.add(Shape::Outline { min: s.min, max: s.max, color: argb(rgba, Some(line_a)), width }, true);
        if fill > 0.0 {
            scene.add(Shape::Fill { min: s.min, max: s.max, color: argb(rgba, Some((fill * near) as u8)) }, true);
        }
        if tracers {
            scene.add(Shape::Line { from: start, to: c, color: argb(rgba, Some(line_a)), width }, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::tests::view;

    #[test]
    fn kinds_colours_and_the_list() {
        let mut r = Registry::new(vec![info()]);
        r.set_on(0, true);
        assert_eq!(kind("minecraft:red_shulker_box"), "shulker_box");
        assert!(
            wanted(&r, "minecraft:lime_shulker_box") && wanted(&r, "minecraft:chest") && !wanted(&r, "minecraft:stone")
        );
        assert_eq!(colour_key("chest_minecart"), "chest");
        let mut scene = Scene::default();
        let far = Storage::block("minecraft:chest", [0, 0, 20]);
        let gone = Storage::block("minecraft:chest", [0, 0, 500]);
        draw(&r, &[far, gone], &view(), &mut scene);
        assert_eq!(scene.shapes.len(), 2, "an outline and a fill for the near one only");
    }
}
