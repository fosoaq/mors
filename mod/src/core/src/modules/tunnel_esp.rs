//! Tunnel ESP: 1×2 tunnels dug through the ground (someone's travel route or a hidden base's way
//! in), shown through walls (height, colour, tunnels only one block wide).

use crate::{
    module::{Category, Info},
    registry::Registry,
    scene::{Scene, Shape, argb},
    setting::Setting,
};

pub const ID: &str = "tunnel_esp";

pub fn info() -> Info {
    Info::new(ID, "Tunnel ESP", Category::Render, "Shows 1×2 tunnels dug through the ground.")
        .setting(Setting::int("range", "Range", 48, 16, 96).unit("blocks"))
        .setting(Setting::int("min_length", "Min length", 4, 2, 32).unit("blocks"))
        .setting(Setting::color("color", "Color", 0x20C0FFFF))
}

/// A tunnel cell: the two air cells and the solid blocks around them, given `solid(dx, dy, dz)`
/// relative to the lower cell. `Some(true)` runs along x, `Some(false)` along z.
pub fn cell(solid: &impl Fn(i32, i32, i32) -> bool) -> Option<bool> {
    if solid(0, 0, 0) || solid(0, 1, 0) || !solid(0, -1, 0) || !solid(0, 2, 0) {
        return None;
    }
    let walls = |dx: i32, dz: i32| solid(dx, 0, dz) && solid(dx, 1, dz) && solid(-dx, 0, -dz) && solid(-dx, 1, -dz);
    match (walls(0, 1), walls(1, 0)) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

pub fn draw(r: &Registry, cells: &[[i32; 3]], scene: &mut Scene) {
    if !r.is_on(ID) {
        return;
    }
    let c = r.color(ID, "color");
    for p in cells {
        let min = [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])];
        let max = [min[0] + 1.0, min[1] + 2.0, min[2] + 1.0];
        scene.add(Shape::Fill { min, max, color: argb(c, Some(50)) }, true);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_tunnel_along_x() {
        // Air at y 0 and 1 in the column x axis; everything else solid.
        let solid = |_dx: i32, dy: i32, dz: i32| !(dz == 0 && (dy == 0 || dy == 1));
        assert_eq!(super::cell(&solid), Some(true));
        let open_room = |_dx: i32, dy: i32, _dz: i32| !(dy == 0 || dy == 1);
        assert_eq!(super::cell(&open_room), None);
    }
}
