//! What modules draw in the world this frame, as plain shapes; the game side turns them into
//! the view's lines and quads, and the labels into HUD text at their points.

/// ARGB.
pub type Argb = u32;

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Line { from: [f64; 3], to: [f64; 3], color: Argb, width: f32 },
    Outline { min: [f64; 3], max: [f64; 3], color: Argb, width: f32 },
    Fill { min: [f64; 3], max: [f64; 3], color: Argb },
    /// A beam up from `base`, `height` blocks.
    Beam { base: [f64; 3], height: f64, color: Argb },
}

/// A shape and whether walls hide it.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub shape: Shape,
    pub through_walls: bool,
}

/// Text over a point, drawn on the HUD.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub at: [f64; 3],
    pub lines: Vec<(String, Argb)>,
    pub background: bool,
    /// Bigger when nearer, as nametags.
    pub scale: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scene {
    pub shapes: Vec<Drawn>,
    pub labels: Vec<Label>,
}

impl Scene {
    pub fn add(&mut self, shape: Shape, through_walls: bool) {
        self.shapes.push(Drawn { shape, through_walls });
    }

    pub fn clear(&mut self) {
        self.shapes.clear();
        self.labels.clear();
    }
}

/// The 12 edges of a box.
pub fn box_edges(min: [f64; 3], max: [f64; 3]) -> [([f64; 3], [f64; 3]); 12] {
    let c = |i: usize| {
        [
            if i & 1 == 0 { min[0] } else { max[0] },
            if i & 2 == 0 { min[1] } else { max[1] },
            if i & 4 == 0 { min[2] } else { max[2] },
        ]
    };
    [
        (c(0), c(1)), (c(2), c(3)), (c(4), c(5)), (c(6), c(7)),
        (c(0), c(2)), (c(1), c(3)), (c(4), c(6)), (c(5), c(7)),
        (c(0), c(4)), (c(1), c(5)), (c(2), c(6)), (c(3), c(7)),
    ]
}

/// The six faces of a box: west, east, north, south, bottom, top.
pub fn box_faces(min: [f64; 3], max: [f64; 3]) -> [[[f64; 3]; 4]; 6] {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = max;
    [
        [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
        [[x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [x1, y0, z1]],
        [[x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [x1, y0, z0]],
        [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
        [[x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1]],
        [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
    ]
}

/// RGBA (settings) to ARGB (drawing), with the alpha replaced when `alpha` is given.
pub fn argb(rgba: u32, alpha: Option<u8>) -> Argb {
    let a = alpha.map_or(rgba & 0xff, u32::from);
    a << 24 | rgba >> 8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_and_colours() {
        let edges = box_edges([0.0; 3], [1.0; 3]);
        for (a, b) in edges {
            let differ = (0..3).filter(|&i| a[i] != b[i]).count();
            assert_eq!(differ, 1, "an edge runs along one axis");
        }
        assert_eq!(argb(0x11223344, None), 0x44112233);
        assert_eq!(argb(0x112233ff, Some(0x40)), 0x40112233);
    }
}
