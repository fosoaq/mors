//! Block ESP: chosen blocks (ores, spawners, debris...) in loaded chunks, boxed through walls,
//! neighbours of one kind joined into one box, with optional tracers.
//!
//! Options: blocks, tracers, a colour per block, merge adjacent, outline, colour by block, max
//! targets, nearest first, and a per-chunk cache that skips sections whose palette can't hold a
//! target. The game side scans chunks (`mod/src/game/world.rs`); this decides what is drawn.

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape, argb},
    setting::Setting,
    world::View,
};
use std::collections::HashMap;

pub const ID: &str = "block_esp";

pub const DEFAULT_BLOCKS: &[&str] =
    &["diamond_ore", "deepslate_diamond_ore", "ancient_debris", "spawner", "trial_spawner", "budding_amethyst"];

pub fn info() -> Info {
    Info::new(ID, "Block ESP", Category::Render, "Boxes chosen blocks (ores, spawners, debris) through walls.")
        .setting(
            Setting::list("blocks", "Blocks", DEFAULT_BLOCKS)
                .of(crate::setting::Ids::Blocks)
                .help("Block ids, with or without minecraft:."),
        )
        .setting(Setting::float("range", "Range", 128.0, 16.0, 512.0, 16.0).unit(" m"))
        .setting(Setting::int("max", "Most boxes", 1024, 64, 8192).help("The nearest ones are drawn."))
        .setting(Setting::bool("join", "Join neighbours", true).help("Touching blocks of one kind share a box."))
        .setting(Setting::int("fill", "Fill", 40, 0, 255).help("How opaque the sides are (0 for none)."))
        .setting(Setting::float("width", "Width", 1.5, 0.5, 4.0, 0.5))
        .setting(Setting::bool("tracers", "Tracers", false))
        .setting(
            Setting::bool("own", "Block colours", true).help("Each known block in its own colour; others in Colour."),
        )
        .setting(Setting::color("color", "Colour", 0xff3b3bff))
}

/// A block's id without `minecraft:`.
fn path(id: &str) -> &str {
    id.strip_prefix("minecraft:").unwrap_or(id).trim()
}

/// The list's entry `id` stands for (1-based, 0 for none): the game's table by block state.
pub fn kind_of(list: &[String], id: &str) -> u16 {
    let p = path(id);
    list.iter().position(|b| path(b) == p).map_or(0, |i| (i + 1).min(u16::MAX as usize) as u16)
}

/// The colour (`0xRRGGBB`) a known block takes.
pub fn own_colour(id: &str) -> Option<u32> {
    let p = path(id);
    let ore = |metal: &str| p.ends_with(&format!("{metal}_ore")) || p == format!("raw_{metal}_block");
    Some(match () {
        _ if ore("diamond") => 0x33ebff,
        _ if ore("emerald") => 0x17dd62,
        _ if p == "nether_gold_ore" || ore("gold") => 0xffd700,
        _ if ore("iron") => 0xd8af93,
        _ if ore("copper") => 0xe07a4a,
        _ if ore("redstone") => 0xff2a2a,
        _ if ore("lapis") => 0x2d5bff,
        _ if ore("coal") => 0x505050,
        _ if p == "nether_quartz_ore" => 0xeee6de,
        _ if p == "ancient_debris" => 0xa0603c,
        _ if p == "spawner" || p == "trial_spawner" || p == "vault" => 0xff8c00,
        _ if p == "budding_amethyst" || p.starts_with("amethyst") => 0xb070ff,
        _ if p.ends_with("portal_frame") || p == "end_portal" || p == "nether_portal" => 0x6a2bd8,
        _ if p == "bedrock" => 0x9090a0,
        _ => return None,
    })
}

/// One block found: its list entry and place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub kind: u16,
    pub pos: [i32; 3],
}

/// What is drawn: a box over one block or a joined group of one kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub kind: u16,
    pub min: [f64; 3],
    pub max: [f64; 3],
}

fn dist2(a: [i32; 3], me: [f64; 3]) -> f64 {
    (0..3).map(|i| (f64::from(a[i]) + 0.5 - me[i]).powi(2)).sum()
}

/// The hits within `range` of `me`, the nearest `max` of them, joined into boxes when `join`.
pub fn boxes(hits: &[Hit], me: [f64; 3], range: f64, max: usize, join: bool) -> Vec<Found> {
    let mut near: Vec<(f64, Hit)> =
        hits.iter().map(|h| (dist2(h.pos, me), *h)).filter(|(d, _)| *d <= range * range).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.truncate(max);
    let unit = |h: &Hit| {
        let p = h.pos.map(f64::from);
        Found { kind: h.kind, min: p, max: [p[0] + 1.0, p[1] + 1.0, p[2] + 1.0] }
    };
    if !join {
        return near.iter().map(|(_, h)| unit(h)).collect();
    }
    let at: HashMap<[i32; 3], u16> = near.iter().map(|(_, h)| (h.pos, h.kind)).collect();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (_, h) in &near {
        if !seen.insert(h.pos) {
            continue;
        }
        let (mut lo, mut hi) = (h.pos, h.pos);
        let mut todo = vec![h.pos];
        while let Some(p) = todo.pop() {
            for i in 0..3 {
                lo[i] = lo[i].min(p[i]);
                hi[i] = hi[i].max(p[i]);
            }
            for d in [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
                let q = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
                if at.get(&q) == Some(&h.kind) && seen.insert(q) {
                    todo.push(q);
                }
            }
        }
        out.push(Found { kind: h.kind, min: lo.map(f64::from), max: [hi[0] + 1, hi[1] + 1, hi[2] + 1].map(f64::from) });
    }
    out
}

pub fn draw(r: &Registry, found: &[Found], view: &View, scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let list = r.list(ID, "blocks");
    let fill = r.int(ID, "fill").clamp(0, 255) as u8;
    let width = r.float(ID, "width") as f32;
    let tracers = r.bool(ID, "tracers");
    let own = r.bool(ID, "own");
    let fallback = r.color(ID, "color");
    let f = view.forward();
    let start = [view.camera[0] + f[0], view.camera[1] + f[1], view.camera[2] + f[2]];
    for b in found {
        let id = list.get(usize::from(b.kind).wrapping_sub(1)).map_or("", String::as_str);
        let rgba = match own.then(|| own_colour(id)).flatten() {
            Some(rgb) => rgb << 8 | (fallback & 0xff),
            None => fallback,
        };
        scene.add(Shape::Outline { min: b.min, max: b.max, color: argb(rgba, None), width }, true);
        if fill > 0 {
            scene.add(Shape::Fill { min: b.min, max: b.max, color: argb(rgba, Some(fill)) }, true);
        }
        if tracers {
            let c = std::array::from_fn(|i| (b.min[i] + b.max[i]) / 2.0);
            scene.add(Shape::Line { from: start, to: c, color: argb(rgba, None), width }, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> Vec<String> {
        vec!["diamond_ore".into(), "minecraft:spawner".into()]
    }

    #[test]
    fn kinds_and_colours() {
        assert_eq!(kind_of(&list(), "minecraft:diamond_ore"), 1);
        assert_eq!(kind_of(&list(), "spawner"), 2);
        assert_eq!(kind_of(&list(), "minecraft:stone"), 0);
        assert_eq!(own_colour("minecraft:deepslate_diamond_ore"), Some(0x33ebff));
        assert_eq!(own_colour("minecraft:nether_gold_ore"), Some(0xffd700));
        assert_eq!(own_colour("minecraft:stone"), None);
    }

    #[test]
    fn nearest_and_joined() {
        let vein = [[0, 0, 5], [1, 0, 5], [1, 1, 5]].map(|pos| Hit { kind: 1, pos });
        let spawner = Hit { kind: 2, pos: [2, 0, 5] };
        let far = Hit { kind: 1, pos: [0, 0, 900] };
        let hits: Vec<Hit> = vein.iter().copied().chain([spawner, far]).collect();
        let joined = boxes(&hits, [0.0; 3], 128.0, 100, true);
        assert_eq!(joined.len(), 2, "the vein and the spawner beside it, not the far one");
        let vein_box = joined.iter().find(|f| f.kind == 1).unwrap();
        assert_eq!((vein_box.min, vein_box.max), ([0.0, 0.0, 5.0], [2.0, 2.0, 6.0]));
        assert_eq!(boxes(&hits, [0.0; 3], 128.0, 100, false).len(), 4);
        let nearest = boxes(&hits, [0.0; 3], 128.0, 1, false);
        assert_eq!(nearest[0].min, [0.0, 0.0, 5.0]);
    }
}
