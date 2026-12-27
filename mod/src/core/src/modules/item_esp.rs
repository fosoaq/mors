//! Item ESP: dropped items boxed and named through walls (box, glow-like fill, colour, names,
//! counts, a filter).

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Label, Scene, Shape, argb},
    setting::Setting,
};

pub const ID: &str = "item_esp";

pub fn info() -> Info {
    Info::new(ID, "Item ESP", Category::Render, "Shows dropped items through walls.")
        .safe()
        .setting(Setting::color("color", "Colour", 0xffd84aff))
        .setting(Setting::bool("names", "Names", true).help("The item's name and count over it."))
        .setting(Setting::float("range", "Range", 64.0, 8.0, 256.0, 8.0).unit(" m"))
        .setting(Setting::int("fill", "Fill", 40, 0, 255))
        .setting(
            Setting::list("only", "Only items", &[])
                .of(crate::setting::Ids::Items)
                .help("Item ids shown (empty: every item)."),
        )
}

/// A dropped item where this frame draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct Dropped {
    pub position: [f64; 3],
    pub item: String,
    pub count: u32,
}

/// `minecraft:golden_apple` as "Golden Apple".
pub fn pretty(id: &str) -> String {
    let short = id.rsplit(':').next().unwrap_or(id);
    short
        .split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn wanted(only: &[String], item: &str) -> bool {
    only.is_empty() || {
        let short = item.strip_prefix("minecraft:").unwrap_or(item);
        only.iter().any(|o| o.trim() == item || o.trim().strip_prefix("minecraft:").unwrap_or(o.trim()) == short)
    }
}

pub fn draw(r: &Registry, items: &[Dropped], eye: [f64; 3], scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let c = r.color(ID, "color");
    let fill = r.int(ID, "fill").clamp(0, 255) as u8;
    let range = r.float(ID, "range");
    let only = r.list(ID, "only");
    let names = r.bool(ID, "names");
    for d in items {
        let p = d.position;
        let dist = ((p[0] - eye[0]).powi(2) + (p[1] - eye[1]).powi(2) + (p[2] - eye[2]).powi(2)).sqrt();
        if dist > range || !wanted(only, &d.item) {
            continue;
        }
        let (min, max) = ([p[0] - 0.125, p[1], p[2] - 0.125], [p[0] + 0.125, p[1] + 0.25, p[2] + 0.125]);
        scene.add(Shape::Outline { min, max, color: argb(c, Some(0xff)), width: 1.5 }, true);
        if fill > 0 {
            scene.add(Shape::Fill { min, max, color: argb(c, Some(fill)) }, true);
        }
        if names {
            let text = if d.count > 1 { format!("{} ×{}", pretty(&d.item), d.count) } else { pretty(&d.item) };
            scene.labels.push(Label {
                at: [p[0], p[1] + 0.5, p[2]],
                lines: vec![(text, argb(c, Some(0xff)))],
                background: true,
                scale: 1.0,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_filter() {
        assert_eq!(pretty("minecraft:golden_apple"), "Golden Apple");
        let mut r = Registry::new(vec![info()]);
        r.set_on(0, true);
        let items = vec![
            Dropped { position: [1.0, 64.0, 0.0], item: "minecraft:diamond".into(), count: 3 },
            Dropped { position: [900.0, 64.0, 0.0], item: "minecraft:dirt".into(), count: 1 },
        ];
        let mut scene = Scene::default();
        draw(&r, &items, [0.0, 65.0, 0.0], &mut scene);
        assert_eq!(scene.labels.len(), 1, "the far one is out of range");
        assert_eq!(scene.labels[0].lines[0].0, "Diamond ×3");
    }
}
