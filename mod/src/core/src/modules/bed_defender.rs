//! Bed Defender: the nearest bed in reach walled in with your blocks, its sides first, then the
//! top (shell layers, sides before the top, under the bed too, blocks, only while sneaking,
//! switch back).

use crate::{
    module::{Category, Info},
    setting::Setting,
};

pub const ID: &str = "bed_defender";

pub fn info() -> Info {
    Info::new(ID, "Bed Defender", Category::World, "Walls in the bed near you with your blocks.")
        .setting(Setting::int("layers", "Layers", 1, 1, 3).help("How thick the shell is."))
        .setting(Setting::bool("sides_first", "Sides first", true))
        .setting(Setting::bool("under", "Under the bed", true))
        .setting(Setting::bool("sneak", "Only while sneaking", false))
        .setting(Setting::int("per_tick", "Blocks per tick", 2, 1, 8))
        .setting(
            Setting::list(
                "blocks",
                "Blocks",
                &[
                    "obsidian",
                    "crying_obsidian",
                    "end_stone",
                    "blackstone",
                    "cobblestone",
                    "stone",
                    "oak_planks",
                    "white_wool",
                ],
            )
            .of(crate::setting::Ids::Blocks),
        )
}

/// The cells of the shell around a bed's two cells, `layers` thick (by Manhattan distance), the
/// sides first when `sides_first` (then nearer layers, then upward), without the cells under the
/// bed unless `under`.
pub fn shell(bed: [[i32; 3]; 2], layers: i32, sides_first: bool, under: bool) -> Vec<[i32; 3]> {
    let y = bed[0][1];
    let mut cells = Vec::new();
    let (lo, hi) = (|a: usize| bed[0][a].min(bed[1][a]) - layers, |a: usize| bed[0][a].max(bed[1][a]) + layers);
    for x in lo(0)..=hi(0) {
        for cy in lo(1)..=hi(1) {
            for z in lo(2)..=hi(2) {
                let c = [x, cy, z];
                let d = bed.iter().map(|b| (0..3).map(|a| (c[a] - b[a]).abs()).sum::<i32>()).min().unwrap_or(0);
                if d == 0 || d > layers || (!under && cy < y) {
                    continue;
                }
                cells.push((c, d));
            }
        }
    }
    cells.sort_by_key(|&(c, d)| {
        let side = c[1] == y;
        (if sides_first { u8::from(!side) } else { 0 }, d, c[1])
    });
    cells.into_iter().map(|(c, _)| c).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn one_layer() {
        let s = super::shell([[0, 64, 0], [1, 64, 0]], 1, true, true);
        // Six around at its level, two over, two under.
        assert_eq!(s.len(), 10);
        assert!(s[..6].iter().all(|c| c[1] == 64));
        assert!(!super::shell([[0, 64, 0], [1, 64, 0]], 1, true, false).iter().any(|c| c[1] < 64));
    }
}
