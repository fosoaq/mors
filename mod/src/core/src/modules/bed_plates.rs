//! Bed Plates: over each bed near you, the blocks walling it in, by kind and count (range, the
//! layers looked at, how many kinds shown). The ground under it isn't a wall.

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Label, Scene, argb},
    setting::Setting,
};

pub const ID: &str = "bed_plates";

pub fn info() -> Info {
    Info::new(ID, "Bed Plates", Category::Render, "Shows what each bed near you is walled in with.")
        .setting(Setting::int("range", "Range", 24, 4, 48).unit(" blocks"))
        .setting(Setting::int("layers", "Layers", 2, 1, 3))
        .setting(Setting::int("kinds", "Kinds shown", 4, 1, 8))
}

/// A bed seen: where to show its plate, and its walls' blocks by count (most first).
#[derive(Clone, Debug, PartialEq)]
pub struct Plate {
    pub at: [f64; 3],
    pub blocks: Vec<(String, u32)>,
}

/// `minecraft:crying_obsidian` as `Crying Obsidian`.
pub fn pretty(id: &str) -> String {
    id.strip_prefix("minecraft:")
        .unwrap_or(id)
        .split('_')
        .map(|w| {
            let mut c = w.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The counts of `names` (air left out), most first, then by name.
pub fn counted(names: impl IntoIterator<Item = String>) -> Vec<(String, u32)> {
    let mut m: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    for n in names {
        *m.entry(n).or_default() += 1;
    }
    let mut v: Vec<(String, u32)> = m.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

pub fn draw(r: &Registry, plates: &[Plate], scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let kinds = r.int(ID, "kinds") as usize;
    for p in plates {
        // The spans of a label share its one line.
        let lines: Vec<(String, u32)> = if p.blocks.is_empty() {
            vec![("Open".to_string(), argb(0xFF5555FF, Some(0xff)))]
        } else {
            let shown: Vec<&(String, u32)> = p.blocks.iter().take(kinds).collect();
            let last = shown.len() - 1;
            shown
                .into_iter()
                .enumerate()
                .map(|(i, (n, c))| {
                    (format!("{} ×{c}{}", pretty(n), if i < last { "   " } else { "" }), argb(0xFFFFFFFF, Some(0xff)))
                })
                .collect()
        };
        scene.labels.push(Label { at: p.at, lines, background: true, scale: 1.0 });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_and_counts() {
        assert_eq!(super::pretty("minecraft:crying_obsidian"), "Crying Obsidian");
        let c = super::counted(["b".to_string(), "a".to_string(), "b".to_string()]);
        assert_eq!(c, [("b".to_string(), 2), ("a".to_string(), 1)]);
    }
}
