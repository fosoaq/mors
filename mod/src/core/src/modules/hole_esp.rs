//! Hole ESP: safe holes for crystal fights, a block wide (and two), walled by bedrock or
//! obsidian (range, double holes, colours by safety, height).

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape, argb},
    setting::Setting,
};

pub const ID: &str = "hole_esp";

pub fn info() -> Info {
    Info::new(ID, "Hole ESP", Category::Render, "Shows holes walled by bedrock or obsidian.")
        .safe()
        .setting(Setting::int("range", "Range", 10, 2, 24).unit(" m"))
        .setting(Setting::int("height", "Below and above", 5, 1, 16).unit(" m"))
        .setting(Setting::bool("doubles", "Double holes", true))
        .setting(Setting::float("box", "Box height", 0.2, 0.0, 1.0, 0.05))
        .setting(Setting::color("bedrock", "Bedrock", 0x5dffa0ff).group("Colours"))
        .setting(Setting::color("obsidian", "Obsidian", 0xff5d6cff).group("Colours"))
        .setting(Setting::color("mixed", "Mixed", 0xffd84aff).group("Colours"))
}

/// What a wall block is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wall {
    Bedrock,
    Blast,
    Other,
    Open,
}

/// A wall block's kind by its id.
pub fn wall(id: &str) -> Wall {
    match id.strip_prefix("minecraft:").unwrap_or(id) {
        "bedrock" => Wall::Bedrock,
        "obsidian"
        | "crying_obsidian"
        | "respawn_anchor"
        | "reinforced_deepslate"
        | "netherite_block"
        | "ender_chest"
        | "anvil" => Wall::Blast,
        "air" | "cave_air" | "void_air" => Wall::Open,
        _ => Wall::Other,
    }
}

/// A hole: its blocks (feet level) and how safe it is: `Bedrock` all bedrock, `Blast` none,
/// `Other` both.
#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    pub cells: Vec<[i32; 3]>,
    pub safety: Wall,
}

/// The hole whose first cell is `at`, read through `block(x, y, z)` (single, or a double hole to
/// +x or +z with `doubles`).
pub fn hole_at(at: [i32; 3], doubles: bool, block: &impl Fn(i32, i32, i32) -> Wall) -> Option<Hole> {
    let [x, y, z] = at;
    let open = |x, y, z| block(x, y, z) == Wall::Open;
    let room = |x, y, z| open(x, y, z) && open(x, y + 1, z) && open(x, y + 2, z);
    if !room(x, y, z) {
        return None;
    }
    let try_cells = |cells: &[[i32; 3]]| -> Option<Wall> {
        let (mut bedrock, mut blast) = (false, false);
        for c in cells {
            let floor = block(c[0], c[1] - 1, c[2]);
            let mut sides = vec![floor];
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let n = [c[0] + dx, c[1], c[2] + dz];
                if cells.contains(&n) {
                    continue;
                }
                sides.push(block(n[0], n[1], n[2]));
            }
            for s in sides {
                match s {
                    Wall::Bedrock => bedrock = true,
                    Wall::Blast => blast = true,
                    _ => return None,
                }
            }
        }
        Some(match (bedrock, blast) {
            (true, false) => Wall::Bedrock,
            (false, true) => Wall::Blast,
            _ => Wall::Other,
        })
    };
    if let Some(s) = try_cells(&[at]) {
        return Some(Hole { cells: vec![at], safety: s });
    }
    if doubles {
        for (dx, dz) in [(1, 0), (0, 1)] {
            let other = [x + dx, y, z + dz];
            if room(other[0], other[1], other[2])
                && let Some(s) = try_cells(&[at, other])
            {
                return Some(Hole { cells: vec![at, other], safety: s });
            }
        }
    }
    None
}

pub fn draw(r: &Registry, holes: &[Hole], scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let h = r.float(ID, "box");
    for hole in holes {
        let c = match hole.safety {
            Wall::Bedrock => r.color(ID, "bedrock"),
            Wall::Blast => r.color(ID, "obsidian"),
            _ => r.color(ID, "mixed"),
        };
        for cell in &hole.cells {
            let min = [f64::from(cell[0]), f64::from(cell[1]), f64::from(cell[2])];
            let max = [min[0] + 1.0, min[1] + h.max(0.01), min[2] + 1.0];
            scene.add(Shape::Outline { min, max, color: argb(c, Some(0xff)), width: 1.5 }, false);
            scene.add(Shape::Fill { min, max, color: argb(c, Some(60)) }, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_and_double() {
        // A bedrock floor at y 63; obsidian walls around (0,64,0); open above.
        let block = |x: i32, y: i32, z: i32| {
            if y == 63 {
                Wall::Bedrock
            } else if y == 64 && !(x == 0 && z == 0) && !(x == 5 && (z == 0 || z == 1)) {
                Wall::Blast
            } else {
                Wall::Open
            }
        };
        let h = hole_at([0, 64, 0], true, &block).unwrap();
        assert_eq!(h.safety, Wall::Other, "a bedrock floor, obsidian walls");
        assert_eq!(h.cells.len(), 1);
        let d = hole_at([5, 64, 0], true, &block).unwrap();
        assert_eq!(d.cells, vec![[5, 64, 0], [5, 64, 1]]);
        assert!(hole_at([5, 64, 0], false, &block).is_none());
        assert!(hole_at([0, 65, 0], true, &block).is_none(), "no floor");
    }
}
